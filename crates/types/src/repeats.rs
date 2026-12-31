//! Tasks that come back as a new card, as exchanged by `/api/repeats`.

use serde::{Deserialize, Serialize};

use crate::Repeat;

/// Body of `PUT /api/tasks/{id}/repeat`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTaskRepeat {
    /// The days on which a new card comes.
    pub repeat: Repeat,
    /// The time zone in which those days begin, such as `America/Denver`.
    pub time_zone: String,
}

/// A task that comes back as a new card.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TaskRepeat {
    /// The newest card. It may have been archived or deleted since.
    pub task_id: String,
    /// The days on which a new card comes.
    pub repeat: Repeat,
    /// The day of the next card, as `YYYY-MM-DD`. The card comes later if the
    /// newest one isn't done by then.
    pub next_date: String,
    /// The due date that the next card gets if it comes on `nextDate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub next_due_date: Option<String>,
}

/// Reply to `GET /api/repeats`, and to each change of a repeat.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct RepeatsData {
    /// The tasks that repeat, in the order in which that was set.
    pub repeats: Vec<TaskRepeat>,
}
