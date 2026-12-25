//! Events from outside calendars. This module is what the rest of the server
//! uses; each source, such as [`google`](crate::google), only has to read one
//! calendar for one period.
//!
//! Events are read when a client asks for them and kept in memory for a minute.
//! They are never stored on disk.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use tohdohboard_types::{CalendarEvent, EventsData};
use tokio::sync::Mutex;

use crate::blocks::Span;
use crate::config::GoogleConfig;
use crate::google::Google;

/// How long events are reused before they are read again.
const FRESH: Duration = Duration::from_secs(60);

/// How long a calendar that couldn't be read is left alone. Without this, each
/// request would wait again for a source that doesn't answer.
const RETRY_AFTER: Duration = Duration::from_secs(15);

/// How many periods are kept in memory.
const MAX_KEPT: usize = 50;

/// All connected calendars.
#[derive(Debug, Default)]
pub struct Calendar {
    google: Option<Google>,
    calendar_ids: Vec<String>,
    memory: Mutex<Memory>,
}

#[derive(Debug, Default)]
struct Memory {
    /// By calendar and period. Kept after they are out of date, to show while
    /// the source can't be reached.
    events: HashMap<(String, Span), Kept>,
    /// When each calendar last failed, and the message for the user.
    failed: HashMap<String, (Instant, String)>,
}

#[derive(Debug, Clone)]
struct Kept {
    read_at: Instant,
    events: Vec<CalendarEvent>,
}

impl Calendar {
    /// Prepares the calendars in the configuration. Doesn't contact them.
    pub fn new(google: Option<&GoogleConfig>) -> Self {
        Self {
            google: google.map(Google::new),
            calendar_ids: google.map(|g| g.calendars.clone()).unwrap_or_default(),
            memory: Mutex::default(),
        }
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
        // Held while reading, so that several clients don't all ask the source.
        let mut memory = self.memory.lock().await;
        let Memory { events: kept, failed } = &mut *memory;
        for id in &self.calendar_ids {
            let key = (id.clone(), *span);
            let is_fresh = kept.get(&key).is_some_and(|k| k.read_at.elapsed() < FRESH);
            let is_left_alone = failed.get(id).is_some_and(|(at, _)| at.elapsed() < RETRY_AFTER);
            if !is_fresh && !is_left_alone {
                match google.events(id, span).await {
                    Ok(events) => {
                        failed.remove(id);
                        kept.insert(key.clone(), Kept { read_at: Instant::now(), events });
                    }
                    Err(e) => {
                        eprintln!("error: could not read calendar {id}: {e:#}");
                        failed.insert(id.clone(), (Instant::now(), format!("Couldn't read the calendar {id}. {e}")));
                    }
                }
            }
            if !is_fresh && let Some((_, problem)) = failed.get(id) {
                data.problems.push(problem.clone());
            }
            if let Some(kept) = kept.get(&key) {
                data.events.extend(kept.events.iter().cloned());
            }
        }
        if kept.len() > MAX_KEPT {
            kept.retain(|_, k| k.read_at.elapsed() < FRESH);
        }
        data
    }
}
