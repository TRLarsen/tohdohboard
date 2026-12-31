//! Goals, sprints and their settings, as exchanged by `/api/planning`,
//! `/api/goals` and `/api/sprints`.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// How far ahead an entry of the goal list looks.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum GoalKind {
    /// A direction for a year or more. Has no progress and no limit.
    Vision,
    /// Something to finish in about one to three months, or a smaller part of
    /// such a goal.
    #[default]
    Goal,
}

/// Where a goal stands.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum GoalState {
    /// Being worked on; pinned above the board.
    #[default]
    Active,
    /// Set aside for later.
    Later,
    /// Reached.
    Done,
    /// Given up.
    Dropped,
}

/// One entry in a goal's progress log.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProgressEntry {
    /// Unique identifier, given by the server.
    pub id: String,
    /// The day it happened, as `YYYY-MM-DD`.
    pub date: String,
    /// How much was added towards the goal's `target`. Negative to correct an
    /// earlier entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub amount: Option<f64>,
    /// What was done; may be empty.
    #[serde(default)]
    pub note: String,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// A vision, a goal, or a smaller goal inside another goal.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    /// Unique identifier, given by the server. A task's `goalId` refers to it.
    pub id: String,
    /// Whether this is a vision or a goal.
    #[serde(default)]
    pub kind: GoalKind,
    /// Short name; for a vision, the whole statement.
    pub title: String,
    /// How to tell that the goal is reached; may be empty.
    #[serde(default)]
    pub measure: String,
    /// The vision or goal that this one is part of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub parent_id: Option<String>,
    /// Where the goal stands.
    #[serde(default)]
    pub state: GoalState,
    /// When it should be reached, as `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub target_date: Option<String>,
    /// For goals that are counted: the number to reach, such as 60 homes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub target: Option<f64>,
    /// What `target` counts, such as `homes`; may be empty.
    #[serde(default)]
    pub unit: String,
    /// Logged progress, oldest day first.
    #[serde(default)]
    pub log: Vec<ProgressEntry>,
    /// When the goal was created (RFC 3339 UTC).
    pub created_at: String,
    /// When the goal was last changed (RFC 3339 UTC).
    pub updated_at: String,
    /// When the goal became done or dropped (RFC 3339 UTC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub closed_at: Option<String>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// What became of a task when its sprint ended.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SprintOutcome {
    /// It was finished.
    Done,
    /// It moved on to the next sprint.
    CarriedOver,
    /// It stayed on the board, outside any sprint.
    Backlog,
    /// It was given up: archived, or no longer on the board.
    Dropped,
}

/// A task's place in a sprint.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SprintTask {
    /// Id of the task.
    pub task_id: String,
    /// When it joined the sprint (RFC 3339 UTC).
    pub added_at: String,
    /// Set when the sprint ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub outcome: Option<SprintOutcome>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// A fixed period with the tasks chosen for it. At most one is open at a time.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Sprint {
    /// Unique identifier, given by the server.
    pub id: String,
    /// First day, as `YYYY-MM-DD`.
    pub start_date: String,
    /// Last day, as `YYYY-MM-DD`.
    pub end_date: String,
    /// What the sprint is mainly about; may be empty.
    #[serde(default)]
    pub focus: String,
    /// The tasks in the sprint, in the order they joined.
    #[serde(default)]
    pub tasks: Vec<SprintTask>,
    /// Notes from the review at the end; may be empty.
    #[serde(default)]
    pub review: String,
    /// When the sprint was ended (RFC 3339 UTC). Unset while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub ended_at: Option<String>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// Planning preferences.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PlanningSettings {
    /// How many goals to have active at once. Going over it only shows a warning.
    pub goal_cap: u32,
    /// Length of a new sprint in days.
    pub sprint_days: u32,
    /// How many hours to plan in a day at most. Going over it only shows a warning.
    pub day_hours: u32,
    /// Id of the column whose tasks are being worked on.
    pub work_column: String,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

impl Default for PlanningSettings {
    fn default() -> Self {
        Self { goal_cap: 3, sprint_days: 14, day_hours: 6, work_column: "doing".into(), extra: Map::new() }
    }
}

/// What a goal's progress is measured in.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ProgressBy {
    /// Amounts in the log, against `target`.
    Count,
    /// Smaller goals finished.
    Goals,
    /// Linked tasks finished.
    Tasks,
}

/// How far along a goal is, worked out by the server.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Progress {
    /// What `done` and `total` count.
    pub by: ProgressBy,
    /// How much is finished.
    pub done: f64,
    /// How much there is; 0 if nothing has been linked yet.
    pub total: f64,
}

/// A goal with its progress.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct GoalStatus {
    /// The goal as stored.
    #[serde(flatten)]
    pub goal: Goal,
    /// How far along it is. Unset for visions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub progress: Option<Progress>,
}

/// The open sprint, with what the server worked out about its tasks.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OpenSprint {
    /// The sprint as stored.
    #[serde(flatten)]
    pub sprint: Sprint,
    /// How many of its tasks are finished, including archived ones.
    #[cfg_attr(test, ts(type = "number"))]
    pub done_count: usize,
    /// Ids of its tasks that are on the board and not finished. Ending the
    /// sprint needs a decision for each of them.
    pub unfinished: Vec<String>,
    /// How many earlier sprints carried a task over, by task id. Tasks that
    /// were never carried over are left out.
    pub carried: BTreeMap<String, u32>,
}

/// Reply to `GET /api/planning`, and to every action that changes a goal, a
/// sprint or the settings.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PlanningData {
    /// Planning preferences.
    pub settings: PlanningSettings,
    /// All visions and goals, soonest target date first.
    pub goals: Vec<GoalStatus>,
    /// The sprint in progress.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub sprint: Option<OpenSprint>,
    /// Sprints that have ended, latest first.
    pub past_sprints: Vec<Sprint>,
    /// Whether more goals are active than `settings.goalCap`.
    pub over_goal_cap: bool,
}

/// Body of `POST /api/goals` (which needs a `title`) and `PATCH
/// /api/goals/{id}`. Fields that are left out stay as they are; `null` clears
/// a field.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GoalChanges {
    /// See `Goal`. Can only be chosen when creating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub kind: Option<GoalKind>,
    /// See `Goal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub title: Option<String>,
    /// See `Goal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub measure: Option<String>,
    /// See `Goal`.
    #[serde(default, deserialize_with = "maybe_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub parent_id: Option<Option<String>>,
    /// See `Goal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub state: Option<GoalState>,
    /// See `Goal`.
    #[serde(default, deserialize_with = "maybe_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub target_date: Option<Option<String>>,
    /// See `Goal`.
    #[serde(default, deserialize_with = "maybe_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub target: Option<Option<f64>>,
    /// See `Goal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub unit: Option<String>,
}

/// Tells `null` (clear the field) from a missing field (leave it alone).
fn maybe_null<'de, T, D>(value: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::deserialize(value).map(Some)
}

/// Body of `POST /api/goals/{id}/log`. Needs an amount or a note.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProgress {
    /// See `ProgressEntry`.
    pub date: String,
    /// See `ProgressEntry`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub amount: Option<f64>,
    /// See `ProgressEntry`.
    #[serde(default)]
    pub note: String,
}

/// Body of `POST /api/sprints`. The length comes from the settings.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSprint {
    /// See `Sprint`.
    pub start_date: String,
    /// See `Sprint`.
    #[serde(default)]
    pub focus: String,
}

/// Body of `PATCH /api/sprints/{id}`. Fields that are left out stay as they are.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SprintChanges {
    /// See `Sprint`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub start_date: Option<String>,
    /// See `Sprint`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub end_date: Option<String>,
    /// See `Sprint`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub focus: Option<String>,
}

/// What to do with a task that isn't finished when its sprint ends.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SprintDecision {
    /// Put it in the next sprint.
    CarryOver,
    /// Keep it on the board, outside any sprint.
    Backlog,
    /// Give it up: move it to the archive, from where it can be restored.
    Drop,
}

/// Body of `POST /api/sprints/{id}/end`.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndSprint {
    /// What to do with each unfinished task, by task id.
    #[serde(default)]
    pub decisions: BTreeMap<String, SprintDecision>,
    /// Notes from the review.
    #[serde(default)]
    pub review: String,
    /// The sprint to start next. Needed to carry tasks over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub next: Option<NewSprint>,
}

/// Body of `PATCH /api/planning/settings`. Fields that are left out stay as
/// they are.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsChanges {
    /// See `PlanningSettings`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub goal_cap: Option<u32>,
    /// See `PlanningSettings`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub sprint_days: Option<u32>,
    /// See `PlanningSettings`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub day_hours: Option<u32>,
    /// See `PlanningSettings`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub work_column: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn goal_changes_tell_null_from_missing() {
        let changes: GoalChanges = serde_json::from_value(json!({ "targetDate": null, "target": 60 })).unwrap();
        assert_eq!(changes.target_date, Some(None));
        assert_eq!(changes.target, Some(Some(60.0)));
        assert_eq!(changes.parent_id, None);
        assert_eq!(serde_json::to_value(&changes).unwrap(), json!({ "targetDate": null, "target": 60.0 }));
    }

    #[test]
    fn unknown_goal_fields_round_trip() {
        let doc = json!({
            "id": "g", "kind": "goal", "title": "t", "measure": "", "state": "active", "unit": "",
            "log": [{ "id": "p", "date": "2026-01-01", "note": "", "mood": "good" }],
            "createdAt": "", "updatedAt": "", "color": "#fff"
        });
        let goal: Goal = serde_json::from_value(doc.clone()).unwrap();
        assert_eq!(serde_json::to_value(&goal).unwrap(), doc);
    }
}
