//! The history of task moves: when each task entered and left a column.
//!
//! It is kept raw, so that the rules for what counts as worked time ([`worked`])
//! can still change.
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

use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tohdohboard_types::WorkSession;

use crate::archive::{task_id, timestamp};
use crate::blocks::Span;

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

/// A line of the history, with only what [`worked`] needs.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Move {
    at: String,
    task_id: String,
    from: Option<Place>,
    to: Option<Place>,
}

#[derive(Deserialize)]
struct Place {
    status: Option<String>,
}

/// A task that passes through the column faster than this was not worked on.
const SHORTEST: Duration = Duration::minutes(1);

/// When tasks were in `column` during `span`, from the text of `moves.jsonl`.
///
/// Damaged lines are skipped. A task that was already in the column when the
/// history began has no known start, so that time is left out.
pub fn worked(history: &str, column: &str, span: &Span) -> Vec<WorkSession> {
    let is_work = |place: &Option<Place>| place.as_ref().is_some_and(|p| p.status.as_deref() == Some(column));
    let mut open: HashMap<String, DateTime<Utc>> = HashMap::new();
    let mut sessions: Vec<(DateTime<Utc>, Option<DateTime<Utc>>, String)> = Vec::new();
    for line in history.lines() {
        let Ok(entry) = serde_json::from_str::<Move>(line) else { continue };
        let Ok(at) = DateTime::parse_from_rfc3339(&entry.at) else { continue };
        let at = at.to_utc();
        match (is_work(&entry.from), is_work(&entry.to)) {
            (false, true) => {
                open.insert(entry.task_id, at);
            }
            (_, false) => {
                if let Some(start) = open.remove(&entry.task_id)
                    && at - start >= SHORTEST
                {
                    sessions.push((start, Some(at), entry.task_id));
                }
            }
            (true, true) => {}
        }
    }
    sessions.extend(open.into_iter().map(|(id, start)| (start, None, id)));
    sessions.retain(|(start, end, _)| *start < span.end && end.is_none_or(|end| end > span.start));
    sessions.sort();
    let session = |(start, end, task_id): (_, Option<_>, _)| WorkSession { task_id, start: timestamp(start), end: end.map(timestamp) };
    sessions.into_iter().map(session).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_follow_the_column() {
        let line = |at: &str, id: &str, from: Option<&str>, to: Option<&str>| {
            let place = |status: Option<&str>| status.map(|status| json!({ "status": status, "contextId": "w" }));
            json!({ "at": format!("2026-01-05T{at}:00.000Z"), "taskId": id, "from": place(from), "to": place(to) }).to_string()
        };
        let (todo, doing, done) = (Some("todo"), Some("doing"), Some("done"));
        let history = [
            line("08:00", "unknown start", doing, done),
            line("08:30", "before", todo, doing),
            line("09:00", "before", doing, done),
            line("10:00", "a", todo, doing),
            "{\"at".into(),
            line("10:30", "a", doing, doing),
            line("11:00", "b", None, doing),
            line("11:30", "a", doing, done),
            line("12:00", "a", done, doing),
            line("12:00", "a", doing, done),
            line("12:30", "b", doing, None),
            line("13:00", "c", todo, doing),
            line("18:00", "after", todo, doing),
        ]
        .join("\n");
        let time = |text: &str| DateTime::parse_from_rfc3339(text).unwrap();
        let span = Span { start: time("2026-01-05T09:00:00Z"), end: time("2026-01-05T17:00:00Z") };
        let found = worked(&history, "doing", &span);
        let found: Vec<_> = found.iter().map(|s| (s.task_id.as_str(), &s.start[11..16], s.end.as_ref().map(|e| &e[11..16]))).collect();
        assert_eq!(found, [("a", "10:00", Some("11:30")), ("b", "11:00", Some("12:30")), ("c", "13:00", None)]);
    }
}
