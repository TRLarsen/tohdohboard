//! The data that the TohdohBoard server, CLI and web app exchange.
//!
//! This crate only describes data. Rules, storage and HTTP belong in the server.
//!
//! The web app's `web/src/types/index.ts` is generated from these types. After
//! changing them, update it with:
//!
//! ```text
//! UPDATE_TYPES=1 cargo test -p tohdohboard-types
//! ```
//!
//! Unknown JSON fields are preserved: every stored type carries an `extra` map
//! (`#[serde(flatten)]`) that captures fields this version does not know about
//! and writes them back unchanged, so an older program never strips data that a
//! newer one added.
//!
//! Loading is deliberately lenient and saving faithful: ids and timestamps are
//! kept as the strings they were stored as (never normalised), a missing
//! `description` or `position` is tolerated, and positions may be any JSON
//! number. One odd value therefore cannot make the board unloadable.

#![warn(missing_docs)]

mod calendar;
mod planning;

pub use calendar::*;
pub use planning::*;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

/// A single task (a card on the board).
///
/// A task sits in one `Context` (swimlane, by id) and one `Column` (status,
/// by id). Neither reference is validated on load.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Task {
    /// Unique identifier, kept exactly as stored (new tasks get a UUID v4).
    pub id: String,
    /// Short, one-line summary.
    pub title: String,
    /// Free-form details; empty string when none were given or the field is missing.
    #[serde(default)]
    pub description: String,
    /// Id of the `Column` the task is in (for example `todo`), not its display name.
    pub status: String,
    /// Id of the `Context` (swimlane) the task belongs to (for example `work`).
    pub context_id: String,
    /// When the task was created, as stored; written as RFC 3339 UTC.
    pub created_at: String,
    /// When the task was last changed, as stored; written as RFC 3339 UTC.
    pub updated_at: String,
    /// Optional due date, a calendar date written as `YYYY-MM-DD` and kept
    /// exactly as stored. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub due_date: Option<String>,
    /// Optional time on `dueDate`, as local time written as `HH:MM`. Without it,
    /// the task is due at the end of the day. Means nothing without `dueDate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub due_time: Option<String>,
    /// Optional day the task is planned to start, stored like `dueDate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub start_date: Option<String>,
    /// Optional time on `startDate`, stored like `dueTime`. Without it, the task
    /// starts at the beginning of the day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub start_time: Option<String>,
    /// Id of the `Goal` the task works towards. The goal may no longer exist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub goal_id: Option<String>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// A task that has been moved to the archive: a `Task` plus when that happened.
///
/// The task fields sit at the top level next to `archivedAt`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArchivedTask {
    /// The task as it was when archived.
    #[serde(flatten)]
    pub task: Task,
    /// When the task was archived, as stored (written as RFC 3339 UTC).
    pub archived_at: String,
}

/// The archive document: `{ "tasks": [ArchivedTask] }`, the reply to `GET /api/archive`.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ArchiveData {
    /// Archived tasks, newest archived first.
    pub tasks: Vec<ArchivedTask>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// A context (swimlane): a horizontal grouping of tasks such as "Work".
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Context {
    /// Stable identifier referenced by a task's `contextId`. Created contexts use
    /// the lowercased name with spaces replaced by `-`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Sort key: contexts are ordered by ascending position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(type = "number"))]
    pub position: Option<Number>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// A column (status) of the board, such as "To Do".
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// Stable identifier referenced by a task's `status`. Created columns use the
    /// lowercased name with spaces replaced by `-`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Sort key: columns are ordered by ascending position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(type = "number"))]
    pub position: Option<Number>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// The whole board document, as in `GET` and `PUT /api/data`. Always loaded and
/// saved as a unit.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TohdohBoardData {
    /// All tasks, in insertion order.
    pub tasks: Vec<Task>,
    /// All contexts (swimlanes).
    pub contexts: Vec<Context>,
    /// All columns (statuses).
    pub columns: Vec<Column>,
    /// Top-level fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub extra: Map<String, Value>,
}

/// Body of `POST /api/archive` and `POST /api/archive/restore`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TaskIds {
    /// Ids of the tasks to move. Unknown ids are ignored.
    pub task_ids: Vec<String>,
}

/// Reply to `POST /api/archive`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ArchivedCount {
    /// How many tasks were moved to the archive.
    #[cfg_attr(test, ts(type = "number"))]
    pub archived: usize,
}

/// Reply to `POST /api/archive/restore`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct RestoredCount {
    /// How many tasks were moved back to the board.
    #[cfg_attr(test, ts(type = "number"))]
    pub restored: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "tasks": [{
                "id": "1a2b3c4d-0000-4000-8000-000000000001",
                "title": "t", "description": "", "status": "todo", "contextId": "work",
                "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-02T00:00:00Z",
                "priority": 3, "labels": ["a", "b"]
            }],
            "contexts": [{ "id": "work", "name": "Work", "position": 0, "color": "#fff" }],
            "columns": [{ "id": "todo", "name": "To Do", "position": 0, "wip": 5 }],
            "version": 2
        })
    }

    #[test]
    fn unknown_fields_round_trip() {
        let original = sample();
        let board: TohdohBoardData = serde_json::from_value(original.clone()).unwrap();
        assert_eq!(board.extra["version"], 2);
        assert_eq!(board.tasks[0].extra["priority"], 3);
        assert_eq!(board.contexts[0].extra["color"], "#fff");
        assert_eq!(board.columns[0].extra["wip"], 5);
        assert_eq!(serde_json::to_value(&board).unwrap(), original);
    }

    #[test]
    fn due_date_is_passed_through_and_omitted_when_unset() {
        let mut doc = sample();
        doc["tasks"][0]["dueDate"] = json!("next tuesday");
        let board: TohdohBoardData = serde_json::from_value(doc.clone()).unwrap();
        assert_eq!(board.tasks[0].due_date.as_deref(), Some("next tuesday"));
        assert_eq!(serde_json::to_value(&board).unwrap(), doc);

        let board: TohdohBoardData = serde_json::from_value(sample()).unwrap();
        assert!(board.tasks[0].due_date.is_none());
        assert!(!serde_json::to_value(&board).unwrap()["tasks"][0].as_object().unwrap().contains_key("dueDate"));
    }

    #[test]
    fn archived_task_round_trips_with_unknown_fields() {
        let mut task = sample()["tasks"][0].clone();
        task["archivedAt"] = json!("2026-02-01T00:00:00Z");
        let doc = json!({ "tasks": [task], "note": "x" });
        let archive: ArchiveData = serde_json::from_value(doc.clone()).unwrap();
        assert_eq!(archive.tasks[0].task.extra["priority"], 3);
        assert!(!archive.tasks[0].task.extra.contains_key("archivedAt"));
        assert_eq!(serde_json::to_value(&archive).unwrap(), doc);
    }

    #[test]
    fn odd_values_load_and_are_written_back_unchanged() {
        let doc = json!({
            "tasks": [
                { "id": "task-123", "title": "a", "status": "todo", "contextId": "work",
                  "createdAt": "yesterday", "updatedAt": "2026-01-02 03:04" },
                { "id": "1A2B3C4D-0000-4000-8000-00000000000A", "title": "b", "description": "",
                  "status": "todo", "contextId": "work",
                  "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-01T00:00:00Z" }
            ],
            "contexts": [{ "id": "work", "name": "Work", "position": 1.5 }],
            "columns": [{ "id": "todo", "name": "To Do" }]
        });
        let board: TohdohBoardData = serde_json::from_value(doc.clone()).unwrap();
        assert_eq!(board.tasks[0].description, "");
        let out = serde_json::to_value(&board).unwrap();
        // Only the missing description is materialised; everything else is untouched.
        assert_eq!(out["tasks"][0]["id"], "task-123");
        assert_eq!(out["tasks"][0]["createdAt"], "yesterday");
        assert_eq!(out["tasks"][0]["updatedAt"], "2026-01-02 03:04");
        assert_eq!(out["tasks"][1]["id"], "1A2B3C4D-0000-4000-8000-00000000000A");
        assert_eq!(out["contexts"], doc["contexts"]);
        assert_eq!(out["columns"], doc["columns"]);
    }

    /// Checks `web/src/types/index.ts`, or rewrites it if `UPDATE_TYPES` is set.
    #[test]
    fn web_types_are_up_to_date() {
        fn declare<T: ts_rs::TS>(cfg: &ts_rs::Config) -> String {
            format!("\n{}export {}\n", T::docs().unwrap_or_default(), T::decl(cfg))
        }
        let cfg = ts_rs::Config::default();
        let expected = [
            "// Generated from crates/types. Do not edit; run: UPDATE_TYPES=1 cargo test -p tohdohboard-types\n".into(),
            declare::<Task>(&cfg),
            declare::<Context>(&cfg),
            declare::<Column>(&cfg),
            declare::<TohdohBoardData>(&cfg),
            declare::<ArchivedTask>(&cfg),
            declare::<ArchiveData>(&cfg),
            declare::<TaskIds>(&cfg),
            declare::<ArchivedCount>(&cfg),
            declare::<RestoredCount>(&cfg),
            declare::<GoalKind>(&cfg),
            declare::<GoalState>(&cfg),
            declare::<ProgressEntry>(&cfg),
            declare::<Goal>(&cfg),
            declare::<SprintOutcome>(&cfg),
            declare::<SprintTask>(&cfg),
            declare::<Sprint>(&cfg),
            declare::<PlanningSettings>(&cfg),
            declare::<ProgressBy>(&cfg),
            declare::<Progress>(&cfg),
            declare::<GoalStatus>(&cfg),
            declare::<OpenSprint>(&cfg),
            declare::<PlanningData>(&cfg),
            declare::<GoalChanges>(&cfg),
            declare::<NewProgress>(&cfg),
            declare::<NewSprint>(&cfg),
            declare::<SprintChanges>(&cfg),
            declare::<SprintDecision>(&cfg),
            declare::<EndSprint>(&cfg),
            declare::<SettingsChanges>(&cfg),
            declare::<CalendarEvent>(&cfg),
            declare::<EventsData>(&cfg),
            declare::<DayPart>(&cfg),
            declare::<BlockTime>(&cfg),
            declare::<Weekday>(&cfg),
            declare::<Repeat>(&cfg),
            declare::<RepeatScope>(&cfg),
            declare::<TimeBlock>(&cfg),
            declare::<BlocksData>(&cfg),
            declare::<FocusReason>(&cfg),
            declare::<FocusData>(&cfg),
            declare::<EventLanes>(&cfg),
            declare::<NewBlock>(&cfg),
            declare::<BlockChanges>(&cfg),
            declare::<WorkPart>(&cfg),
            declare::<WorkSession>(&cfg),
            declare::<WorkedData>(&cfg),
            declare::<NewWork>(&cfg),
            declare::<WorkChanges>(&cfg),
        ]
        .concat();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/types/index.ts");
        if std::env::var_os("UPDATE_TYPES").is_some() {
            std::fs::write(path, expected).unwrap();
        } else {
            assert!(
                std::fs::read_to_string(path).unwrap() == expected,
                "web/src/types/index.ts is out of date; run: UPDATE_TYPES=1 cargo test -p tohdohboard-types"
            );
        }
    }
}
