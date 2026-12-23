//! Calendar events and time blocks, as exchanged by `/api/events` and
//! `/api/blocks`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// An event read from a connected calendar. TohdohBoard never changes these.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    /// Identifier, unique together with `calendarId`.
    pub id: String,
    /// Which calendar it is from.
    pub calendar_id: String,
    /// Shared by all repeats of a recurring event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub series_id: Option<String>,
    /// Title; empty if the event has none or it isn't shared.
    pub title: String,
    /// Whether it takes whole days. Then `start` and `end` are dates.
    pub all_day: bool,
    /// When it starts: RFC 3339 with an offset, or `YYYY-MM-DD`.
    pub start: String,
    /// When it is over, in the same form. The last day of an all-day event is
    /// the day before.
    pub end: String,
}

/// Reply to `GET /api/events`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct EventsData {
    /// Whether a calendar is set up in the server's configuration.
    pub connected: bool,
    /// The events in the period, earliest first.
    pub events: Vec<CalendarEvent>,
    /// Messages for the user about calendars that couldn't be read. Their
    /// events are missing or out of date.
    pub problems: Vec<String>,
}

/// A part of a day, for plans without a fixed time.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum DayPart {
    /// Any time that day.
    Any,
    /// Before noon.
    Morning,
    /// After noon.
    Afternoon,
    /// At the end of the day.
    Evening,
}

/// When a time block is.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum BlockTime {
    /// From one time to another.
    Fixed {
        /// Start, as RFC 3339 with an offset.
        start: String,
        /// End, as RFC 3339 with an offset.
        end: String,
        /// The time zone it was planned in, such as `America/Denver`.
        time_zone: String,
    },
    /// Some time during a part of a day.
    Loose {
        /// The day, as `YYYY-MM-DD`.
        date: String,
        /// The part of the day.
        part: DayPart,
    },
}

/// Time set aside for a task, or for something that isn't on the board. A task
/// can have several.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TimeBlock {
    /// Unique identifier, given by the server.
    pub id: String,
    /// The task it is for. The task may have been archived or deleted since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub task_id: Option<String>,
    /// What it is for. With a `taskId`, the task's title when the block was made.
    pub title: String,
    /// When it is.
    pub time: BlockTime,
    /// When the block was created (RFC 3339 UTC).
    pub created_at: String,
    /// When the block was last changed (RFC 3339 UTC).
    pub updated_at: String,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// Reply to `GET /api/blocks`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct BlocksData {
    /// The blocks in the period, in the order they were created.
    pub blocks: Vec<TimeBlock>,
}

/// Body of `POST /api/blocks`. Needs a `taskId` or a `title`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBlock {
    /// The task it is for. It has to be on the board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub task_id: Option<String>,
    /// What it is for. Ignored if there is a `taskId`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub title: Option<String>,
    /// When it is.
    pub time: BlockTime,
}

/// Body of `PATCH /api/blocks/{id}`. Fields that are left out stay as they are.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlockChanges {
    /// See `TimeBlock`. Can't be changed on a block for a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub title: Option<String>,
    /// See `TimeBlock`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub time: Option<BlockTime>,
}
