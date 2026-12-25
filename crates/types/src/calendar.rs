//! Calendar events, as exchanged by `/api/events`, time blocks, by `/api/blocks`,
//! and worked time, by `/api/worked`.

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
    /// Title; empty if the event has none, or if the calendar shares only when
    /// its owner is busy.
    pub title: String,
    /// Whether it takes whole days. Then `start` and `end` are dates.
    pub all_day: bool,
    /// When it starts: RFC 3339 with an offset, or `YYYY-MM-DD`.
    pub start: String,
    /// When it is over, in the same form. The last day of an all-day event is
    /// the day before.
    pub end: String,
    /// The swimlanes to focus while it runs, as set by `PUT /api/events/lanes`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(test, ts(optional, as = "Option<Vec<String>>"))]
    pub context_ids: Vec<String>,
}

/// Body of `PUT /api/events/lanes`: the swimlanes to focus while events with
/// this title run, such as each "Work" in a calendar.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventLanes {
    /// The `calendarId` of the events.
    pub calendar_id: String,
    /// The title of the events. Capital letters don't matter.
    pub title: String,
    /// Ids of the swimlanes. They have to be on the board. None means that the
    /// events don't focus anything.
    pub context_ids: Vec<String>,
}

/// Reply to `GET /api/events`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct EventsData {
    /// Whether a calendar is set up in the server's configuration.
    pub connected: bool,
    /// The events in the period, one calendar after the other, each earliest first.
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

/// A day of the week.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[allow(missing_docs)]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// On which days a time block repeats: on days of the week, or once a month. It
/// keeps its local time when the clocks change.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Repeat {
    /// The days of the week; none if it repeats each month. In a request, no days
    /// and no `monthDay` mean that it doesn't repeat.
    pub days: Vec<Weekday>,
    /// With 2, it is on those days only every second week, counted from the week
    /// of the first entry, or in a request, of `time`. Weeks start on Monday. Left out if it is every week.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub weeks: Option<u8>,
    /// The day of each month, from 1 to 31. In a month without that day, it is
    /// on the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub month_day: Option<u8>,
    /// The last day it can be on, as `YYYY-MM-DD`. Without it, it goes on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub until: Option<String>,
}

/// Which entries of a repeating time block a change is for.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum RepeatScope {
    /// Only the one on the given day. It becomes a block of its own.
    One,
    /// The one on the given day and all after it. Earlier ones stay as they were.
    Later,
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
    /// What to do in this block, such as "Write the introduction"; may be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[cfg_attr(test, ts(optional, as = "Option<String>"))]
    pub note: String,
    /// The swimlanes to focus while it runs, for a block such as "Work" that
    /// isn't for a task. They may have been deleted since. A block for a task
    /// focuses the swimlane of the task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(test, ts(optional, as = "Option<Vec<String>>"))]
    pub context_ids: Vec<String>,
    /// When it is. For a repeating block that is stored, the first time; in the
    /// reply to `GET /api/blocks`, one of the times in the period.
    pub time: BlockTime,
    /// Set if it repeats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub repeat: Option<Repeat>,
    /// Days on which it doesn't repeat, as `YYYY-MM-DD`: that entry was deleted
    /// or changed on its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(test, ts(optional, as = "Option<Vec<String>>"))]
    pub skipped: Vec<String>,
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
    /// The blocks in the period, in the order they were created. A repeating
    /// block is there once for each time, always with the same `id`.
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
    /// See `TimeBlock`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub note: Option<String>,
    /// See `TimeBlock`. They have to be on the board. Ignored if there is a
    /// `taskId`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub context_ids: Option<Vec<String>>,
    /// When it is.
    pub time: BlockTime,
    /// On which days it repeats. It starts on the first of them that isn't
    /// before `time`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub repeat: Option<Repeat>,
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
    pub note: Option<String>,
    /// See `TimeBlock`. They have to be on the board, and can't be set on a
    /// block for a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub context_ids: Option<Vec<String>>,
    /// See `TimeBlock`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub time: Option<BlockTime>,
    /// On which days it repeats from now on. If it is left out and `time` moves
    /// to another day of the week, the block repeats on that day instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub repeat: Option<Repeat>,
}

/// Something planned for now that focuses swimlanes.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct FocusReason {
    /// The title of the task or the time block.
    pub title: String,
    /// When it is over, as RFC 3339 with an offset.
    pub end: String,
}

/// Reply to `GET /api/focus`: what to concentrate on now, according to the time
/// blocks. Blocks without a fixed time don't count.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FocusData {
    /// The swimlanes of everything that is planned for now, in the order of the
    /// board. Empty if nothing is.
    pub context_ids: Vec<String>,
    /// Why they are in focus, first the one that is over first.
    pub reasons: Vec<FocusReason>,
}

/// A part of a worked session that counts as worked.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WorkPart {
    /// When it starts (RFC 3339 UTC).
    pub start: String,
    /// When it ends (RFC 3339 UTC).
    pub end: String,
    /// How many tasks were worked on at once. The time is split evenly between
    /// them, so that half of it counts if this is 2.
    pub split_between: usize,
}

/// A time during which a task was worked on: when it was in the column for work
/// (`workColumn` in `PlanningSettings`), unless that was corrected by hand.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WorkSession {
    /// Unique identifier, given by the server. Stays the same when the session
    /// is corrected.
    pub id: String,
    /// Id of the task.
    pub task_id: String,
    /// When it started (RFC 3339 UTC).
    pub start: String,
    /// When it ended (RFC 3339 UTC). Missing while it goes on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub end: Option<String>,
    /// Whether it was corrected or added by hand.
    pub edited: bool,
    /// What counts of it, until now if it goes on. A gap is a pause for a short
    /// task.
    pub parts: Vec<WorkPart>,
}

/// Reply to `GET /api/worked`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct WorkedData {
    /// The sessions that are at least partly in the period, in the order in
    /// which they started. Their start and end can be outside it.
    pub sessions: Vec<WorkSession>,
}

/// Body of `POST /api/worked`: worked time that wasn't recorded.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewWork {
    /// Id of the task. It has to be on the board.
    pub task_id: String,
    /// Start, as RFC 3339 with an offset.
    pub start: String,
    /// End, as RFC 3339 with an offset.
    pub end: String,
}

/// Body of `PATCH /api/worked/{id}`. Fields that are left out stay as they are,
/// so a session that goes on still does if only its start is corrected.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkChanges {
    /// Start, as RFC 3339 with an offset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub start: Option<String>,
    /// End, as RFC 3339 with an offset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub end: Option<String>,
}
