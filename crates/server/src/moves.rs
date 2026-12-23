//! The history of task moves: when each task entered and left a column.
//!
//! Nothing reads it yet. It is recorded from the start so that time spent on
//! tasks can be shown later, and it is kept raw so that the rules for that can
//! still change.
//!
//! `moves.jsonl` holds one JSON object per line, oldest first:
//!
//! ```json
//! {"at":"2026-01-02T03:04:05.678Z","taskId":"a","from":{"status":"todo","contextId":"work"},"to":{"status":"doing","contextId":"work"}}
//! ```
//!
//! `from` is `null` for a task that is new on the board or was restored from the
//! archive. `to` is `null` for one that was deleted or archived. `at` is when
//! the server saved the change.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::archive::task_id;

/// The moves that turn the board `before` into `after`. Tasks without a string
/// `id` are left out.
pub fn between(before: &Value, after: &Value, at: &str) -> Vec<Value> {
    let (before, after) = (places(before), places(after));
    let by_id: HashMap<_, _> = before.iter().cloned().collect();
    let still_there: HashMap<_, _> = after.iter().cloned().collect();
    let entry = |id: &str, from: Option<&Value>, to: Option<&Value>| {
        json!({ "at": at, "taskId": id, "from": from, "to": to })
    };
    let gone = before
        .iter()
        .filter(|(id, _)| !still_there.contains_key(id))
        .map(|(id, from)| entry(id, Some(from), None));
    let moved = after
        .iter()
        .filter(|(id, to)| by_id.get(id) != Some(to))
        .map(|(id, to)| entry(id, by_id.get(id), Some(to)));
    gone.chain(moved).collect()
}

/// Each task's id, and its column and swimlane.
fn places(board: &Value) -> Vec<(&str, Value)> {
    let tasks = board.get("tasks").and_then(Value::as_array);
    tasks
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let place = json!({ "status": t.get("status"), "contextId": t.get("contextId") });
            Some((task_id(t)?, place))
        })
        .collect()
}
