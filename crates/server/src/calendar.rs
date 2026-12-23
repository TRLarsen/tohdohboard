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

/// How many periods are kept in memory.
const MAX_KEPT: usize = 50;

/// All connected calendars.
#[derive(Debug, Default)]
pub struct Calendar {
    google: Option<Google>,
    calendar_ids: Vec<String>,
    /// Events by calendar and period. Kept after they are out of date, to show
    /// while the source can't be reached.
    kept: Mutex<HashMap<(String, Span), Kept>>,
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
            kept: Mutex::default(),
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
        // Held while reading, so that several clients don't all ask Google.
        let mut kept = self.kept.lock().await;
        for id in &self.calendar_ids {
            let key = (id.clone(), *span);
            if kept.get(&key).is_none_or(|k| k.read_at.elapsed() >= FRESH) {
                match google.events(id, span).await {
                    Ok(events) => {
                        let read_at = Instant::now();
                        kept.insert(key.clone(), Kept { read_at, events });
                    }
                    Err(e) => {
                        eprintln!("error: could not read calendar {id}: {e:#}");
                        let problem = format!("Couldn't read the calendar {id}. {e}");
                        if !data.problems.contains(&problem) {
                            data.problems.push(problem);
                        }
                    }
                }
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
