//! Events from outside calendars. This module is what the rest of the server
//! uses; each source, such as [`google`](crate::google), only has to read one
//! calendar for one period.
//!
//! Events are read when a client asks for them and kept in memory for a minute.
//! They are never stored on disk.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::Context;
use chrono::{DateTime, TimeDelta, Utc};
use tohdohboard_types::{CalendarEvent, EventsData};

use crate::blocks::Span;
use crate::config::GoogleConfig;
use crate::google::{Google, UNREACHABLE};

/// How long events are reused before they are read again.
const FRESH: TimeDelta = TimeDelta::seconds(60);

/// How long a calendar that couldn't be read is left alone. Without this, each
/// request would wait again for a source that doesn't answer.
const RETRY_AFTER: TimeDelta = TimeDelta::seconds(15);

/// How long [`Calendar::events_soon`] waits.
const SOON: std::time::Duration = std::time::Duration::from_secs(1);

/// How long reading one calendar may take.
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// How many periods are kept in memory for each calendar.
const MAX_KEPT: usize = 50;

/// All connected calendars.
#[derive(Debug, Default)]
pub struct Calendar {
    google: Option<Arc<Google>>,
    sources: Vec<Arc<Source>>,
}

/// One calendar, and what is remembered of it.
#[derive(Debug)]
struct Source {
    id: String,
    /// With when each period was last asked for.
    periods: Mutex<HashMap<Span, LastUsed<Arc<Period>>>>,
    /// When reading last failed, and the message for the user.
    failed: Mutex<Option<(DateTime<Utc>, String)>>,
    /// What [`Calendar::events_soon`] last read.
    last: Mutex<Vec<CalendarEvent>>,
}

type LastUsed<T> = (DateTime<Utc>, T);

/// The events of one period. Kept after they are out of date, to show while the
/// source can't be reached. Locked while they are being read, so that several
/// clients don't all ask the source.
type Period = tokio::sync::Mutex<Option<Kept>>;

#[derive(Debug)]
struct Kept {
    read_at: DateTime<Utc>,
    events: Vec<CalendarEvent>,
}

/// Whether `time` is less than `limit` ago. Uses the clock, because the time
/// that a computer sleeps has to count too.
fn is_recent(time: DateTime<Utc>, limit: TimeDelta) -> bool {
    let age = Utc::now() - time;
    age >= TimeDelta::zero() && age < limit
}

impl Calendar {
    /// Prepares the calendars in the configuration. Doesn't contact them.
    pub fn new(google: Option<&GoogleConfig>) -> Self {
        let source = |id: &String| {
            Arc::new(Source {
                id: id.clone(),
                periods: Mutex::default(),
                failed: Mutex::default(),
                last: Mutex::default(),
            })
        };
        Self {
            google: google.map(|config| Arc::new(Google::new(config))),
            sources: google.map(|g| g.calendars.iter().map(source).collect()).unwrap_or_default(),
        }
    }

    /// Like [`Calendar::events`], for what can't wait for a slow source: after a
    /// second, or if a calendar can't be read, it answers with the events that
    /// this last read. They can be from another period. Reading goes on, so the
    /// next answer has the new ones.
    pub async fn events_soon(&self, span: Span) -> Vec<CalendarEvent> {
        let Some(google) = &self.google else {
            return Vec::new();
        };
        let deadline = tokio::time::Instant::now() + SOON;
        let reads: Vec<_> = self
            .sources
            .iter()
            .map(|source| {
                let (source, google) = (source.clone(), google.clone());
                tokio::spawn(async move {
                    let (events, problem) = source.clone().read(google, span).await;
                    if problem.is_none() {
                        *source.last.lock().unwrap() = events;
                    }
                })
            })
            .collect();
        for read in reads {
            // Late or not, `last` has the best there is.
            let _ = tokio::time::timeout_at(deadline, read).await;
        }
        self.sources.iter().flat_map(|source| source.last.lock().unwrap().clone()).collect()
    }

    /// The events that are at least partly in `span`.
    pub async fn events(&self, span: &Span) -> EventsData {
        let mut data = EventsData {
            connected: self.google.is_some(),
            events: Vec::new(),
            problems: Vec::new(),
        };
        let Some(google) = &self.google else {
            return data;
        };
        if self.sources.is_empty() {
            data.problems.push("The server's settings don't list any Google calendars.".into());
        }
        // As tasks of their own, they run at the same time, and what they read
        // is kept even if the client doesn't wait for it.
        let reads: Vec<_> = self
            .sources
            .iter()
            .map(|source| tokio::spawn(source.clone().read(google.clone(), *span)))
            .collect();
        for read in reads {
            let (events, problem) = read.await.expect("reading a calendar doesn't panic");
            data.events.extend(events);
            data.problems.extend(problem);
        }
        data
    }
}

impl Source {
    /// The events in `span`, and a message for the user if they may be missing
    /// or out of date.
    async fn read(self: Arc<Self>, google: Arc<Google>, span: Span) -> (Vec<CalendarEvent>, Option<String>) {
        let period = self.period(span);
        let mut kept = period.lock().await;
        let mut problem = None;
        if !kept.as_ref().is_some_and(|k| is_recent(k.read_at, FRESH)) {
            problem = self.recent_failure();
            if problem.is_none() {
                let reading = tokio::time::timeout(TIMEOUT, google.events(&self.id, &span));
                match reading.await.context(UNREACHABLE).flatten() {
                    Ok(events) => {
                        *self.failed.lock().unwrap() = None;
                        *kept = Some(Kept { read_at: Utc::now(), events });
                    }
                    Err(e) => {
                        eprintln!("error: could not read calendar {}: {e:#}", self.id);
                        let text = format!("Couldn't read the calendar {}. {e}", self.id);
                        *self.failed.lock().unwrap() = Some((Utc::now(), text.clone()));
                        problem = Some(text);
                    }
                }
            }
        }
        (kept.as_ref().map(|k| k.events.clone()).unwrap_or_default(), problem)
    }

    fn recent_failure(&self) -> Option<String> {
        let failed = self.failed.lock().unwrap();
        failed.as_ref().filter(|(at, _)| is_recent(*at, RETRY_AFTER)).map(|(_, problem)| problem.clone())
    }

    /// What is kept for `span`. Forgets the period that hasn't been asked for
    /// the longest if there are too many.
    fn period(&self, span: Span) -> Arc<Period> {
        let mut periods = self.periods.lock().unwrap();
        if !periods.contains_key(&span) && periods.len() >= MAX_KEPT {
            let oldest = periods.iter().min_by_key(|(_, (used, _))| *used).map(|(span, _)| *span);
            oldest.and_then(|span| periods.remove(&span));
        }
        let (used, period) = periods.entry(span).or_default();
        *used = Utc::now();
        period.clone()
    }
}
