//! Tasks that come back as a new card, such as a weekly report: the rules, as
//! functions over [`Repeats`]. Like [`planning`](crate::planning), without I/O.
//!
//! Nothing runs in the background: due cards are added when a client loads the
//! board, like the archive sweep.

use chrono::{DateTime, Days, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tohdohboard_types::{NewTaskRepeat, Repeat, RepeatsData, TaskRepeat};

use crate::archive::{task_id, timestamp};
use crate::blocks::{is_repeat_day, parse_zone};
use crate::planning::{Refusal, new_id, parse_date};

/// The version of the `repeats.json` format that this server writes.
pub const FORMAT_VERSION: u32 = 1;

/// The document stored in `repeats.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repeats {
    /// See [`FORMAT_VERSION`].
    pub format_version: u32,
    /// The repeating tasks, in the order in which that was set.
    #[serde(default)]
    pub series: Vec<Series>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Repeats {
    fn default() -> Self {
        Self { format_version: FORMAT_VERSION, series: Vec::new(), extra: Map::new() }
    }
}

/// A repeating task: one card after the other, never two unfinished ones.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    /// The newest card.
    pub task_id: String,
    /// The cards before it. A request about one of them is about this series: the
    /// client may not know yet that a new card has come.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub old_task_ids: Vec<String>,
    /// The id that the next card gets. It is chosen in advance, so that a crash
    /// between two file writes can't lead to the same card twice.
    pub next_task_id: String,
    /// The days on which a new card comes.
    pub repeat: Repeat,
    /// The time zone in which those days begin.
    pub time_zone: String,
    /// The repeat day that the newest card is for, as `YYYY-MM-DD`.
    pub day: String,
    /// When each card starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Moment>,
    /// When each card is due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Moment>,
    /// What the next card gets from the newest one, such as its title. Kept here
    /// because that card may be deleted.
    pub template: Map<String, Value>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Series {
    fn has(&self, id: &str) -> bool {
        self.task_id == id || self.old_task_ids.iter().any(|old| old == id)
    }
}

/// A start or due date, counted from the repeat day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Moment {
    /// How many days after the repeat day. Negative if it is before.
    pub days_later: i64,
    /// The time on that day, as `HH:MM`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
}

/// A card that was added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCard {
    /// The card before it.
    pub old_id: String,
    /// Its own id.
    pub id: String,
    /// Today, in the time zone of the series.
    pub today: NaiveDate,
}

type Result<T> = std::result::Result<T, Refusal>;

fn invalid<T>(text: impl Into<String>) -> Result<T> {
    Err(Refusal::Invalid(text.into()))
}

/// The fields of a card that belong to it alone. The dates are in [`Series`].
const OWN_FIELDS: [&str; 9] =
    ["id", "status", "createdAt", "updatedAt", "archivedAt", "startDate", "startTime", "dueDate", "dueTime"];

fn template_of(task: &Value) -> Map<String, Value> {
    let fields = task.as_object().into_iter().flatten();
    fields.filter(|(name, _)| !OWN_FIELDS.contains(&name.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn text<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
    value.get(field)?.as_str()
}

fn list<'a>(board: &'a Value, name: &str) -> &'a [Value] {
    board.get(name).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn find_task<'a>(board: &'a Value, id: &str) -> Option<&'a Value> {
    list(board, "tasks").iter().find(|t| task_id(t) == Some(id))
}

/// Every repeat has a day within any stretch of this many days.
const LONGEST_GAP: usize = 400;

/// The first repeat day after `day`, unless the repeat ends before it.
fn next_day(repeat: &Repeat, day: NaiveDate) -> Option<NaiveDate> {
    let next = day.iter_days().skip(1).take(LONGEST_GAP).find(|d| is_repeat_day(repeat, day, *d))?;
    repeat.until.as_ref().is_none_or(|until| next.to_string() <= *until).then_some(next)
}

/// The last repeat day up to and including `day`.
fn last_day(repeat: &Repeat, day: NaiveDate) -> Option<NaiveDate> {
    (0..LONGEST_GAP as u64).filter_map(|n| day.checked_sub_days(Days::new(n))).find(|d| is_repeat_day(repeat, day, *d))
}

fn today_in(zone: &str, now: DateTime<Utc>) -> Result<NaiveDate> {
    let zone: Tz = parse_zone(zone)?;
    Ok(now.with_timezone(&zone).date_naive())
}

/// Makes a task on `board` repeat, or changes how it does. The card counts for
/// the repeat day up to which it starts, or else is due; later cards keep the
/// same distance to theirs.
pub fn set(repeats: &mut Repeats, id: &str, new: NewTaskRepeat, board: &Value, now: DateTime<Utc>) -> Result<()> {
    let Some(task) = find_task(board, id) else {
        return Err(Refusal::NotFound("This task is no longer on the board.".into()));
    };
    let NewTaskRepeat { mut repeat, time_zone, move_dates } = new;
    repeat.days.sort_unstable();
    repeat.days.dedup();
    if let Some(until) = &repeat.until {
        parse_date(until)?;
    }
    let today = today_in(&time_zone, now)?;
    let stored = repeats.series.iter().position(|s| s.has(id));

    let on_card = |date, time| Some((parse_date(text(task, date)?).ok()?, text(task, time).map(str::to_owned)));
    let (start, due, earliest) = match stored.map(|index| &repeats.series[index]) {
        // The dates that the newest card got when it came.
        Some(series) if !move_dates => {
            let day = parse_date(&series.day)?;
            let planned = |m: &Option<Moment>| Some((date_of(m, day)?, m.as_ref()?.time.clone()));
            (planned(&series.start), planned(&series.due), day)
        }
        _ => (on_card("startDate", "startTime"), on_card("dueDate", "dueTime"), today),
    };
    let from = start.as_ref().or(due.as_ref()).map_or(earliest, |(date, _)| *date);
    let (Some(own_day), Some(day)) = (last_day(&repeat, from), last_day(&repeat, from.max(earliest))) else {
        return invalid("Choose the days on which a new card comes.");
    };
    if next_day(&repeat, day).is_none() {
        return invalid("No new card would come before the last day.");
    }
    let moment = |(date, time): (NaiveDate, _)| Moment { days_later: (date - own_day).num_days(), time };
    let (start, due, day) = (start.map(moment), due.map(moment), day.to_string());
    match stored {
        Some(index) => {
            let old = &mut repeats.series[index];
            *old = Series { repeat, time_zone, day, start, due, ..old.clone() };
        }
        None => repeats.series.push(Series {
            task_id: id.to_owned(),
            old_task_ids: Vec::new(),
            next_task_id: new_id(),
            repeat,
            time_zone,
            day,
            start,
            due,
            template: template_of(task),
            extra: Map::new(),
        }),
    }
    Ok(())
}

/// Stops a task from repeating. Its cards stay.
pub fn stop(repeats: &mut Repeats, id: &str) {
    repeats.series.retain(|s| !s.has(id));
}

/// Takes over changes to the cards on `board`, such as a new title, for the next
/// cards. Returns whether there were any.
pub fn update_templates(repeats: &mut Repeats, board: &Value) -> bool {
    let mut changed = false;
    for series in &mut repeats.series {
        if let Some(template) = find_task(board, &series.task_id).map(template_of)
            && template != series.template
        {
            series.template = template;
            changed = true;
        }
    }
    changed
}

/// Adds the cards that are due to `board`, and returns them.
///
/// A card is due once its day has come and the card before it is done, archived
/// or deleted. If several days have passed, only the last one gets a card.
/// A series ends with its last card, or when its swimlane was deleted.
pub fn add_due(repeats: &mut Repeats, board: &mut Value, done_column: &str, now: DateTime<Utc>) -> Vec<NewCard> {
    let mut added = Vec::new();
    let Some(column) = first_column(board) else { return added };
    repeats.series.retain_mut(|series| {
        if find_task(board, &series.task_id).is_some_and(|t| is_open(t, board, done_column)) {
            return true;
        }
        let Some((day, today)) = due_day(series, now) else { return true };
        let lane = series.template.get("contextId").and_then(Value::as_str);
        if !list(board, "contexts").iter().any(|c| text(c, "id") == lane) {
            return false;
        }
        // It is already there after a crash.
        if find_task(board, &series.next_task_id).is_none() {
            let Some(tasks) = board.get_mut("tasks").and_then(Value::as_array_mut) else { return true };
            tasks.push(new_task(series, day, &column, now));
        }
        let id = std::mem::replace(&mut series.next_task_id, new_id());
        let old_id = std::mem::replace(&mut series.task_id, id.clone());
        series.old_task_ids.push(old_id.clone());
        series.day = day.to_string();
        added.push(NewCard { old_id, id, today });
        next_day(&series.repeat, day).is_some()
    });
    added
}

/// Whether a card still has to be done. One whose column was deleted can't be seen
/// any more.
fn is_open(task: &Value, board: &Value, done_column: &str) -> bool {
    let status = text(task, "status");
    status != Some(done_column) && list(board, "columns").iter().any(|c| text(c, "id") == status)
}

/// The last repeat day until today, if there was one since the newest card's.
/// The other day is today.
fn due_day(series: &Series, now: DateTime<Utc>) -> Option<(NaiveDate, NaiveDate)> {
    let today = today_in(&series.time_zone, now).ok()?;
    let mut due = None;
    let mut day = parse_date(&series.day).ok()?;
    while let Some(next) = next_day(&series.repeat, day).filter(|next| *next <= today) {
        due = Some((next, today));
        day = next;
    }
    due
}

fn new_task(series: &Series, day: NaiveDate, column: &str, now: DateTime<Utc>) -> Value {
    let mut task = series.template.clone();
    let mut set = |name: &str, value: String| task.insert(name.to_owned(), Value::String(value));
    set("id", series.next_task_id.clone());
    set("status", column.to_owned());
    set("createdAt", timestamp(now));
    set("updatedAt", timestamp(now));
    for (moment, date_field, time_field) in
        [(&series.start, "startDate", "startTime"), (&series.due, "dueDate", "dueTime")]
    {
        let Some(date) = date_of(moment, day) else { continue };
        set(date_field, date.to_string());
        if let Some(time) = moment.as_ref().and_then(|m| m.time.clone()) {
            set(time_field, time);
        }
    }
    Value::Object(task)
}

fn date_of(moment: &Option<Moment>, day: NaiveDate) -> Option<NaiveDate> {
    let later = Duration::try_days(moment.as_ref()?.days_later)?;
    day.checked_add_signed(later)
}

/// The id of the column that is shown first.
fn first_column(board: &Value) -> Option<String> {
    let position = |c: &Value| c.get("position").and_then(Value::as_f64).unwrap_or(0.0);
    let first = list(board, "columns").iter().min_by(|a, b| position(a).total_cmp(&position(b)))?;
    text(first, "id").map(str::to_owned)
}

/// What clients show about the repeating tasks.
pub fn overview(repeats: &Repeats) -> RepeatsData {
    let shown = |series: &Series| {
        let next = next_day(&series.repeat, parse_date(&series.day).ok()?)?;
        Some(TaskRepeat {
            task_id: series.task_id.clone(),
            repeat: series.repeat.clone(),
            next_date: next.to_string(),
            next_due_date: date_of(&series.due, next).map(|d| d.to_string()),
        })
    };
    RepeatsData { repeats: repeats.series.iter().filter_map(shown).collect() }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Noon in Denver.
    fn at(date: &str) -> DateTime<Utc> {
        format!("{date}T19:00:00Z").parse().unwrap()
    }

    fn board(task: Value) -> Value {
        json!({
            "tasks": [task],
            "contexts": [{ "id": "work" }],
            "columns": [{ "id": "done", "position": 2 }, { "id": "todo", "position": 0 }]
        })
    }

    fn report() -> Value {
        json!({ "id": "a", "title": "Report", "status": "todo", "contextId": "work", "goalId": "g",
                "updatedAt": "x", "startDate": "2026-01-06", "dueDate": "2026-01-09", "dueTime": "17:00" })
    }

    fn on(days: Value) -> NewTaskRepeat {
        serde_json::from_value(json!({ "repeat": days, "timeZone": "America/Denver" })).unwrap()
    }

    fn mondays() -> NewTaskRepeat {
        on(json!({ "days": ["mon"] }))
    }

    fn set_on(board: &Value, new: NewTaskRepeat, today: &str) -> Repeats {
        let mut repeats = Repeats::default();
        set(&mut repeats, "a", new, board, at(today)).unwrap();
        repeats
    }

    fn next(repeats: &Repeats) -> (String, Option<String>) {
        let shown = overview(repeats).repeats.remove(0);
        (shown.next_date, shown.next_due_date)
    }

    #[test]
    fn the_next_card_comes_on_its_day_once_the_last_is_done() {
        let mut board = board(report());
        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        assert_eq!(next(&repeats), ("2026-01-12".into(), Some("2026-01-16".into())));

        // Unfinished, then finished before the day.
        assert!(add_due(&mut repeats, &mut board, "done", at("2026-01-13")).is_empty());
        board["tasks"][0]["status"] = json!("done");
        assert!(add_due(&mut repeats, &mut board, "done", at("2026-01-11")).is_empty());

        let cards = add_due(&mut repeats, &mut board, "done", at("2026-01-13"));
        assert_eq!(cards.len(), 1);
        let new = &board["tasks"][1];
        let expected = json!({ "id": cards[0].id, "title": "Report", "status": "todo", "contextId": "work", "goalId": "g",
            "createdAt": "2026-01-13T19:00:00.000Z", "updatedAt": "2026-01-13T19:00:00.000Z",
            "startDate": "2026-01-13", "dueDate": "2026-01-16", "dueTime": "17:00" });
        assert_eq!(*new, expected);
        // The new one isn't done.
        assert!(add_due(&mut repeats, &mut board, "done", at("2026-01-30")).is_empty());
    }

    #[test]
    fn missed_days_get_one_card() {
        let mut board = board(report());
        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        board["tasks"] = json!([]);
        add_due(&mut repeats, &mut board, "done", at("2026-02-04"));
        assert_eq!(board["tasks"].as_array().unwrap().len(), 1);
        assert_eq!(board["tasks"][0]["dueDate"], "2026-02-06");
        assert_eq!(next(&repeats).0, "2026-02-09");
    }

    #[test]
    fn dates_keep_their_distance_to_the_day() {
        let task = |dates: Value| {
            let mut task = json!({ "id": "a", "contextId": "work" });
            task.as_object_mut().unwrap().extend(dates.as_object().unwrap().clone());
            board(task)
        };
        for (dates, next_card, next_due) in [
            (json!({}), "2026-01-12", None),
            // Overdue: the next card must not be.
            (json!({ "dueDate": "2025-12-26" }), "2026-01-12", Some("2026-01-16")),
            // For a later week: that week already has its card.
            (json!({ "dueDate": "2026-01-23" }), "2026-01-26", Some("2026-01-30")),
            (json!({ "startDate": "2026-01-05", "dueDate": "2026-01-14" }), "2026-01-12", Some("2026-01-21")),
            (json!({ "dueDate": "soon" }), "2026-01-12", None),
        ] {
            let repeats = set_on(&task(dates), mondays(), "2026-01-07");
            assert_eq!(next(&repeats), (next_card.into(), next_due.map(Into::into)));
        }
    }

    #[test]
    fn a_later_title_is_used_even_if_the_card_is_deleted() {
        let mut board = board(report());
        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        assert!(!update_templates(&mut repeats, &board));
        board["tasks"][0]["status"] = json!("doing");
        board["tasks"][0]["dueDate"] = json!("2026-01-12");
        assert!(!update_templates(&mut repeats, &board));
        board["tasks"][0]["title"] = json!("Short report");
        assert!(update_templates(&mut repeats, &board));
        board["tasks"] = json!([]);
        assert!(!update_templates(&mut repeats, &board));
        add_due(&mut repeats, &mut board, "done", at("2026-01-12"));
        assert_eq!(board["tasks"][0]["title"], "Short report");
        // Postponing one card doesn't postpone the later ones.
        assert_eq!(board["tasks"][0]["dueDate"], "2026-01-16");
    }

    #[test]
    fn a_card_that_was_added_before_a_crash_is_not_added_again() {
        let mut board = board(report());
        board["tasks"][0]["status"] = json!("done");
        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        let mut unsaved = repeats.clone();
        let first = add_due(&mut unsaved, &mut board, "done", at("2026-01-12"));
        assert_eq!(add_due(&mut repeats, &mut board, "done", at("2026-01-12")), first);
        assert_eq!(board["tasks"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn it_ends_after_the_last_day_or_with_its_swimlane() {
        let mut board = board(report());
        board["tasks"][0]["status"] = json!("done");
        let mut repeats = set_on(&board, on(json!({ "days": ["mon"], "until": "2026-01-18" })), "2026-01-07");
        assert_eq!(add_due(&mut repeats, &mut board, "done", at("2026-02-01")).len(), 1);
        assert_eq!(board["tasks"][1]["dueDate"], "2026-01-16");
        assert!(repeats.series.is_empty());

        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        board["contexts"] = json!([]);
        assert!(add_due(&mut repeats, &mut board, "done", at("2026-01-12")).is_empty());
        assert!(repeats.series.is_empty());
    }

    #[test]
    fn the_day_begins_in_the_users_time_zone() {
        let mut board = board(report());
        board["tasks"][0]["status"] = json!("done");
        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        let mut add_at = |time: &str| add_due(&mut repeats, &mut board, "done", time.parse().unwrap()).len();
        assert_eq!(add_at("2026-01-12T06:59:00Z"), 0);
        assert_eq!(add_at("2026-01-12T07:00:00Z"), 1);
    }

    #[test]
    fn a_change_that_names_an_older_card_changes_the_same_series() {
        let mut board = board(report());
        board["tasks"][0]["status"] = json!("done");
        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        let id = add_due(&mut repeats, &mut board, "done", at("2026-01-13")).remove(0).id;
        set(&mut repeats, "a", on(json!({ "days": ["mon"], "until": "2026-03-01" })), &board, at("2026-01-13")).unwrap();
        assert_eq!((repeats.series.len(), &repeats.series[0].task_id), (1, &id));
        assert_eq!(next(&repeats), ("2026-01-19".into(), Some("2026-01-23".into())));
        stop(&mut repeats, "a");
        assert!(repeats.series.is_empty());
    }

    #[test]
    fn a_change_keeps_the_dates_of_later_cards_unless_asked_to_move_them() {
        let mut board = board(report());
        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        // This card alone is postponed by a week and two days.
        board["tasks"][0]["startDate"] = json!("2026-01-15");
        board["tasks"][0]["dueDate"] = json!("2026-01-18");
        let mut change = |new| {
            set(&mut repeats, "a", new, &board, at("2026-01-14")).unwrap();
            next(&repeats)
        };
        assert_eq!(change(on(json!({ "days": ["mon"], "until": "2026-03-01" }))), ("2026-01-12".into(), Some("2026-01-16".into())));
        // Another day for new cards doesn't change the day they are due.
        assert_eq!(change(on(json!({ "days": ["tue"] }))), ("2026-01-13".into(), Some("2026-01-16".into())));
        assert_eq!(change(mondays()), ("2026-01-12".into(), Some("2026-01-16".into())));
        let moved = NewTaskRepeat { move_dates: true, ..mondays() };
        assert_eq!(change(moved), ("2026-01-19".into(), Some("2026-01-25".into())));
    }

    #[test]
    fn a_card_in_a_deleted_column_does_not_hold_up_the_next() {
        let mut board = board(report());
        let mut repeats = set_on(&board, mondays(), "2026-01-07");
        board["tasks"][0]["status"] = json!("gone");
        board["columns"] = json!([{ "id": "new" }, { "id": "done", "position": 1 }]);
        assert_eq!(add_due(&mut repeats, &mut board, "done", at("2026-01-12")).len(), 1);
        assert_eq!(board["tasks"][1]["status"], "new");
    }

    #[test]
    fn bad_repeats_are_refused() {
        let board = board(report());
        let mut bad_zone = mondays();
        bad_zone.time_zone = "Mars".into();
        for new in [
            on(json!({ "days": [] })),
            on(json!({ "days": ["mon"], "until": "2026-01-11" })),
            on(json!({ "days": ["mon"], "until": "soon" })),
            bad_zone,
        ] {
            let mut repeats = Repeats::default();
            assert!(set(&mut repeats, "a", new, &board, at("2026-01-07")).is_err());
            assert!(repeats.series.is_empty());
        }
        assert!(set(&mut Repeats::default(), "gone", mondays(), &board, at("2026-01-07")).is_err());
    }
}
