//! Focus: which swimlanes the time blocks and the events of outside calendars say
//! to concentrate on. Like [`blocks`](crate::blocks), without I/O.

use chrono::{DateTime, Duration, NaiveTime, Utc};
use serde_json::{Map, Value};
use tohdohboard_types::{BlockTime, CalendarEvent, EventLanes, FocusData, FocusReason, TimeBlock};

use crate::archive::task_id;
use crate::blocks::{Blocks, EventRule, Span, check_lanes, parse_time, within};
use crate::planning::Refusal;

/// The ids of the swimlanes on `board`, in their order.
pub(crate) fn lane_ids(board: &Value) -> Vec<&str> {
    let lanes = board.get("contexts").and_then(Value::as_array);
    let mut lanes: Vec<&Value> = lanes.into_iter().flatten().collect();
    // A missing position counts as 0, as in the clients.
    let position = |lane: &Value| lane.get("position").and_then(Value::as_f64).unwrap_or_default();
    lanes.sort_by(|a, b| position(a).total_cmp(&position(b)));
    lanes.into_iter().filter_map(|lane| lane.get("id")?.as_str()).collect()
}

/// Sets which swimlanes the events with a title focus.
///
/// # Errors
///
/// Refuses swimlanes that aren't on `board`, and events without a title, which
/// can't be told apart.
pub fn set_event_lanes(blocks: &mut Blocks, new: EventLanes, board: &Value) -> Result<(), Refusal> {
    if new.title.trim().is_empty() {
        return Err(Refusal::Invalid("An event without a title can't focus swimlanes.".into()));
    }
    let rules = &mut blocks.event_lanes;
    let index = rules.iter().position(|rule| is_for(rule, &new.calendar_id, &new.title));
    let old = index.map(|i| rules[i].context_ids.as_slice()).unwrap_or_default();
    let context_ids = check_lanes(new.context_ids, old, board)?;
    match index {
        Some(index) if context_ids.is_empty() => {
            rules.remove(index);
        }
        Some(index) => rules[index].context_ids = context_ids,
        None if context_ids.is_empty() => {}
        None => rules.push(EventRule {
            calendar_id: new.calendar_id,
            title: new.title.trim().to_owned(),
            context_ids,
            extra: Map::new(),
        }),
    }
    Ok(())
}

/// Fills in the swimlanes that `events` focus.
pub fn add_lanes(events: &mut [CalendarEvent], rules: &[EventRule]) {
    for event in events {
        if let Some(rule) = rules.iter().find(|rule| is_for(rule, &event.calendar_id, &event.title)) {
            event.context_ids = rule.context_ids.clone();
        }
    }
}

fn is_for(rule: &EventRule, calendar_id: &str, title: &str) -> bool {
    rule.calendar_id == calendar_id && rule.title.trim().to_lowercase() == title.trim().to_lowercase()
}

/// The UTC day of `now`. Events are remembered by period, so asking for the
/// same one all day avoids reading them for every request.
pub fn day_around(now: DateTime<Utc>) -> Span {
    let start = now.date_naive().and_time(NaiveTime::MIN).and_utc();
    Span { start: start.into(), end: (start + Duration::days(1)).into() }
}

/// What `blocks` and `events` put in focus at `now`. Those whose task or
/// swimlanes are no longer on `board` don't count, nor do all-day events.
pub fn at(blocks: Vec<TimeBlock>, events: Vec<CalendarEvent>, board: &Value, now: DateTime<Utc>) -> FocusData {
    let lanes = lane_ids(board);
    let span = Span { start: now.into(), end: (now + Duration::seconds(1)).into() };
    let mut running: Vec<(String, String, Vec<String>)> = Vec::new();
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
        running.push((title, end, ids));
    }
    for event in events {
        let runs = |start, end| start <= now && now < end;
        if !event.all_day
            && let (Ok(start), Ok(end)) = (parse_time(&event.start), parse_time(&event.end))
            && runs(start, end)
        {
            running.push((event.title, event.end, event.context_ids));
        }
    }

    let mut wanted: Vec<String> = Vec::new();
    let mut reasons = Vec::new();
    for (title, end, mut ids) in running {
        ids.retain(|id| lanes.contains(&id.as_str()));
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
        let data = at(blocks.to_vec(), Vec::new(), &board, now.parse().unwrap());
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

    #[test]
    fn events_count_by_their_calendar_and_title() {
        let board = json!({ "contexts": [{ "id": "work" }, { "id": "home" }] });
        let rule = |title: &str, lanes: &[&str]| {
            EventLanes { calendar_id: "me".into(), title: title.into(), context_ids: lanes.iter().map(|&s| s.into()).collect() }
        };
        let mut stored = Blocks::default();
        set_event_lanes(&mut stored, rule("work ", &["work"]), &board).unwrap();
        set_event_lanes(&mut stored, rule("Work", &["home"]), &board).unwrap();
        assert_eq!(json!(stored.event_lanes), json!([{ "calendarId": "me", "title": "work", "contextIds": ["home"] }]));
        // What a later version stores stays.
        stored.event_lanes[0].extra.insert("color".into(), json!("red"));
        let text = serde_json::to_string(&stored).unwrap();
        stored = serde_json::from_str(&text).unwrap();
        set_event_lanes(&mut stored, rule("Work", &["home"]), &board).unwrap();
        assert_eq!(stored.event_lanes[0].extra["color"], "red");
        assert!(set_event_lanes(&mut stored, rule(" ", &["home"]), &board).is_err());
        assert!(set_event_lanes(&mut stored, rule("Work", &["gone"]), &board).is_err());

        let event = |calendar: &str, title: &str, all_day: bool, start: &str, end: &str| CalendarEvent {
            id: "e".into(), calendar_id: calendar.into(), series_id: None, title: title.into(),
            all_day, start: start.into(), end: end.into(), context_ids: Vec::new(),
        };
        let (start, end) = ("2026-01-05T09:00:00-07:00", "2026-01-05T17:00:00-07:00");
        let mut events = vec![
            event("me", "WORK", false, start, end),
            event("me", "Work", true, "2026-01-05", "2026-01-06"),
            event("me", "Lunch", false, start, end),
            event("someone else", "Work", false, start, end),
        ];
        add_lanes(&mut events, &stored.event_lanes);
        let focus = |now: &str| at(Vec::new(), events.clone(), &board, now.parse().unwrap());
        let found = focus("2026-01-05T16:00:00Z");
        assert_eq!((found.context_ids, found.reasons.len()), (vec!["home".to_owned()], 1));
        assert!(focus("2026-01-05T15:59:59Z").reasons.is_empty() && focus("2026-01-06T00:00:00Z").reasons.is_empty());

        set_event_lanes(&mut stored, rule("Work", &[]), &board).unwrap();
        assert!(stored.event_lanes.is_empty());
    }

    #[test]
    fn events_are_asked_for_by_whole_days() {
        let day = |now: &str| day_around(now.parse().unwrap());
        assert_eq!(day("2026-01-05T00:00:00Z"), day("2026-01-05T23:59:59Z"));
        assert_ne!(day("2026-01-05T00:00:00Z"), day("2026-01-06T00:00:00Z"));
    }
}
