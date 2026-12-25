//! Focus: which swimlanes the time blocks say to concentrate on. Like
//! [`blocks`](crate::blocks), without I/O.

use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use tohdohboard_types::{BlockTime, FocusData, FocusReason, TimeBlock};

use crate::archive::task_id;
use crate::blocks::{Span, parse_time, within};

/// The ids of the swimlanes on `board`, in their order.
pub(crate) fn lane_ids(board: &Value) -> Vec<&str> {
    let lanes = board.get("contexts").and_then(Value::as_array);
    let mut lanes: Vec<&Value> = lanes.into_iter().flatten().collect();
    // A missing position counts as 0, as in the clients.
    let position = |lane: &Value| lane.get("position").and_then(Value::as_f64).unwrap_or_default();
    lanes.sort_by(|a, b| position(a).total_cmp(&position(b)));
    lanes.into_iter().filter_map(|lane| lane.get("id")?.as_str()).collect()
}

/// What `blocks` put in focus at `now`. Blocks whose task or swimlanes are no
/// longer on `board` don't count.
pub fn at(blocks: Vec<TimeBlock>, board: &Value, now: DateTime<Utc>) -> FocusData {
    let lanes = lane_ids(board);
    let span = Span { start: now.into(), end: (now + Duration::seconds(1)).into() };
    let mut wanted: Vec<String> = Vec::new();
    let mut reasons = Vec::new();
    for block in within(blocks, &span) {
        let BlockTime::Fixed { end, .. } = block.time else { continue };
        let (title, ids) = match &block.task_id {
            Some(id) => {
                let tasks = board.get("tasks").and_then(Value::as_array);
                let Some(task) = tasks.into_iter().flatten().find(|t| task_id(t) == Some(id)) else { continue };
                let text = |field: &str| task.get(field).and_then(Value::as_str).map(str::to_owned);
                (text("title").unwrap_or(block.title), text("contextId").into_iter().collect())
            }
            None => (block.title, block.context_ids),
        };
        let ids: Vec<String> = ids.into_iter().filter(|id| lanes.contains(&id.as_str())).collect();
        if !ids.is_empty() {
            wanted.extend(ids);
            reasons.push(FocusReason { title, end });
        }
    }
    reasons.sort_by_key(|reason| parse_time(&reason.end).ok());
    let context_ids = lanes.into_iter().filter(|lane| wanted.iter().any(|id| id == lane)).map(str::to_owned).collect();
    FocusData { context_ids, reasons }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn block(fields: Value, start: &str, end: &str) -> TimeBlock {
        let mut block = json!({
            "id": "b", "title": "Work", "createdAt": "", "updatedAt": "",
            "time": { "kind": "fixed", "start": start, "end": end, "timeZone": "America/Denver" },
        });
        block.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        serde_json::from_value(block).unwrap()
    }

    fn focus(blocks: &[TimeBlock], now: &str) -> (Vec<String>, Vec<String>) {
        let board = json!({
            "contexts": [{ "id": "home", "position": 1 }, { "id": "work", "position": 0 }, { "id": "school", "position": 2 }],
            "tasks": [{ "id": "a", "title": "Essay", "contextId": "school" }, { "id": "lost", "title": "Lost", "contextId": "gone" }],
        });
        let data = at(blocks.to_vec(), &board, now.parse().unwrap());
        (data.context_ids, data.reasons.into_iter().map(|r| r.title).collect())
    }

    fn found(lanes: &[&str], titles: &[&str]) -> (Vec<String>, Vec<String>) {
        let owned = |list: &[&str]| list.iter().map(|&s| s.to_owned()).collect();
        (owned(lanes), owned(titles))
    }

    #[test]
    fn all_blocks_that_run_count() {
        let blocks = [
            block(json!({ "contextIds": ["home", "work", "gone"] }), "2026-01-05T09:00:00-07:00", "2026-01-05T17:00:00-07:00"),
            block(json!({ "taskId": "a", "title": "Old title" }), "2026-01-05T10:00:00-07:00", "2026-01-05T11:00:00-07:00"),
        ];
        assert_eq!(focus(&blocks, "2026-01-05T15:59:59Z"), found(&[], &[]));
        assert_eq!(focus(&blocks, "2026-01-05T16:00:00Z"), found(&["work", "home"], &["Work"]));
        assert_eq!(focus(&blocks, "2026-01-05T17:30:00Z"), found(&["work", "home", "school"], &["Essay", "Work"]));
        // The end is not part of a block.
        assert_eq!(focus(&blocks, "2026-01-05T18:00:00Z"), found(&["work", "home"], &["Work"]));
        assert_eq!(focus(&blocks, "2026-01-06T00:00:00Z"), found(&[], &[]));
    }

    #[test]
    fn blocks_without_a_swimlane_or_a_set_time_do_not_count() {
        let (start, end) = ("2026-01-05T09:00:00-07:00", "2026-01-05T17:00:00-07:00");
        let loose = json!({ "contextIds": ["work"], "time": { "kind": "loose", "date": "2026-01-05", "part": "any" } });
        let blocks = [json!({}), json!({ "contextIds": ["gone"] }), json!({ "taskId": "archived" }), json!({ "taskId": "lost" }), loose];
        assert_eq!(focus(&blocks.map(|fields| block(fields, start, end)), "2026-01-05T18:00:00Z"), found(&[], &[]));
    }

    #[test]
    fn repeating_blocks_count_on_their_days_and_past_midnight() {
        let fields = json!({ "contextIds": ["home"], "repeat": { "days": ["mon", "tue"] }, "skipped": ["2026-01-12"] });
        let blocks = [block(fields, "2026-01-05T22:00:00-07:00", "2026-01-06T02:00:00-07:00")];
        for (now, runs) in [
            ("2026-01-13T05:30:00Z", false), // skipped
            ("2026-01-14T05:30:00Z", true),  // Tuesday, 10:30 PM
            ("2026-01-14T08:30:00Z", true),  // Wednesday, 1:30 AM
            ("2026-01-15T05:30:00Z", false), // Wednesday, 10:30 PM
            ("2026-07-07T04:30:00Z", true),  // Monday, 10:30 PM in summer
        ] {
            assert_eq!(!focus(&blocks, now).0.is_empty(), runs, "{now}");
        }
    }
}
