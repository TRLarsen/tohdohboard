//! Tests that press keys and look at the screen.

use crate::tui::app::{App, View};
use crate::tui::change::{Change, Refusal};
use crate::tui::day::midnight;
use crate::tui::draw;
use crate::tui::server::{Reply, Request, Snapshot};
use chrono::{DateTime, Duration, Local, NaiveDate};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, channel};

fn day() -> NaiveDate {
    "2026-03-04".parse().unwrap()
}

/// A time on [`day`].
fn at(hour: i64, minute: i64) -> DateTime<Local> {
    midnight(day()) + Duration::minutes(hour * 60 + minute)
}

fn task(id: &str, lane: &str, column: &str, more: Value) -> Value {
    let mut task = json!({
        "id": id, "title": format!("Task {id}"), "status": column, "contextId": lane, "createdAt": "", "updatedAt": ""
    });
    task.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    task
}

/// The same as it is stored.
fn text(hour: i64, minute: i64) -> String {
    at(hour, minute).to_rfc3339()
}

fn snapshot() -> Snapshot {
    let board = json!({
        "tasks": [
            task("a", "work", "todo", json!({ "dueDate": "2026-03-03" })),
            task("b", "work", "todo", json!({})),
            task("c", "work", "doing", json!({ "dueDate": "2026-03-04", "dueTime": "10:00" })),
            task("d", "home", "todo", json!({ "title": "A title\u{1b}[31m that is much too long for its column" })),
            task("lost", "gone", "todo", json!({})),
        ],
        "contexts": [{ "id": "work", "name": "Work" }, { "id": "home", "name": "Home" }],
        "columns": [{ "id": "todo", "name": "To Do" }, { "id": "doing", "name": "Doing" }, { "id": "done", "name": "Done" }],
    });
    let planning = json!({
        "settings": {}, "goals": [], "pastSprints": [], "overGoalCap": false,
        "sprint": {
            "id": "s", "startDate": "2026-03-01", "endDate": "2026-03-14", "focus": "Focus", "doneCount": 0,
            "tasks": [{ "taskId": "b", "addedAt": "" }], "unfinished": ["b"], "carried": {}
        }
    });
    let fixed = |start: String, end: String| json!({ "kind": "fixed", "start": start, "end": end, "timeZone": "UTC" });
    let block = |task: Option<&str>, title: &str, time: Value| {
        let mut block = json!({ "id": title, "title": title, "time": time, "createdAt": "", "updatedAt": "" });
        if let Some(task) = task {
            block["taskId"] = task.into();
        }
        block
    };
    Snapshot {
        board: serde_json::from_value(board).unwrap(),
        planning: serde_json::from_value(planning).unwrap(),
        day: day(),
        blocks: serde_json::from_value(json!([
            block(None, "Sleep", fixed(text(-2, 0), text(6, 0))),
            block(Some("c"), "Task c", fixed(text(8, 0), text(10, 0))),
            block(Some("b"), "Task b", json!({ "kind": "loose", "date": "2026-03-04", "part": "evening" })),
            block(Some("x"), "Archived task", fixed(text(12, 0), text(13, 0))),
        ]))
        .unwrap(),
        sessions: serde_json::from_value(json!([{
            "id": "1", "taskId": "c", "start": text(9, 0), "end": text(11, 0), "edited": false,
            "parts": [{ "start": text(9, 0), "end": text(11, 0), "splitBetween": 2 }]
        }]))
        .unwrap(),
    }
}

/// An app that has loaded [`snapshot`], and what it asks of the server.
fn app() -> (App, Receiver<Request>) {
    let (sender, requests) = channel();
    let mut app = App::new(sender, at(11, 30));
    app.on_reply(Reply { changed: None, latest: Ok(snapshot()) });
    (app, requests)
}

fn press(app: &mut App, keys: &str) {
    for key in keys.chars() {
        app.on_key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE));
    }
}

fn selected(app: &App) -> &str {
    app.cursor.task.as_deref().unwrap_or("nothing")
}

/// The lines on the screen.
fn screen(app: &App, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw::draw(frame, app)).unwrap();
    let cells = terminal.backend().buffer().content().chunks(width.into());
    cells.map(|line| line.iter().map(|cell| cell.symbol()).collect::<String>().trim_end().to_owned()).collect()
}

#[test]
fn the_board_shows_lanes_and_columns() {
    let (app, _requests) = app();
    let screen = screen(&app, 90, 20);
    assert_eq!(screen[1], "  To Do 4                       Doing 1                       Done 0");
    assert!(screen[2].starts_with("▾ Work (3) ──"), "{}", screen[2]);
    assert_eq!(screen[3], "  Task a                Mar 3   Task c                Mar 4");
    assert_eq!(screen[4], "• Task b");
    // Control characters could change the terminal.
    assert_eq!(screen[6], "  A title[31m that is much …");
    assert!(screen.iter().any(|line| line == "Work, To Do · due 2026-03-03"), "{screen:?}");
    let header = &self::screen(&app, 130, 20)[0];
    assert!(header.contains("Focus: 0 of 1 done, until 2026-03-14") && header.ends_with("column is unknown: 1"), "{header}");
}

#[test]
fn the_cursor_moves_through_lanes_and_stays_on_its_task() {
    let (mut app, _requests) = app();
    assert_eq!(selected(&app), "a");
    press(&mut app, "jj");
    assert_eq!(selected(&app), "d");
    press(&mut app, "l");
    assert_eq!((selected(&app), app.cursor.column.as_str()), ("nothing", "doing"));
    press(&mut app, "k");
    assert_eq!(selected(&app), "c");
    press(&mut app, "hj");
    assert_eq!(selected(&app), "b");

    // Moved elsewhere, then deleted there.
    let mut latest = snapshot();
    latest.board.tasks[1].status = "doing".into();
    app.on_reply(Reply { changed: None, latest: Ok(latest) });
    assert_eq!((selected(&app), app.cursor.row), ("b", 0));
    let mut latest = snapshot();
    latest.board.tasks.remove(1);
    app.on_reply(Reply { changed: None, latest: Ok(latest) });
    assert_eq!(selected(&app), "c");
}

#[test]
fn a_folded_lane_is_one_line() {
    let (mut app, _requests) = app();
    press(&mut app, "j ");
    assert_eq!(selected(&app), "nothing");
    assert!(screen(&app, 90, 20)[2].starts_with("▸ Work (3)"));
    press(&mut app, "j");
    assert_eq!(selected(&app), "d");
    press(&mut app, "k ");
    assert_eq!(selected(&app), "a");
}

#[test]
fn the_day_shows_planned_and_worked_time() {
    let (mut app, _requests) = app();
    press(&mut app, "2j");
    let screen = screen(&app, 100, 24);
    assert_eq!(screen[1], "Wednesday, March 4, 2026 (today)");
    let line = |text: &str| screen.iter().find(|line| line.contains(text)).unwrap_or_else(|| panic!("{text}: {screen:#?}"));
    // Sleep doesn't stretch the hours, so nothing of it is visible.
    assert!(line("  Sleep").ends_with("6h") && !line("  Sleep").contains('▀'));
    assert!(line("Task b (evening)").contains('│'));
    // Four hours from 8 to 12 take 17 of the 51 columns; half of the two worked hours counts.
    let bar: String = line("  Task c").chars().skip(34).take(18).collect();
    assert_eq!(bar, "▀▀▀▀▀▀▀▀▀◆▄▄▄  │  ");
    assert!(line("  Task c").ends_with("2h / 1h"));
    assert!(line("Archived task").ends_with("1h"));
    assert!(screen.contains(&"No longer on the board".to_owned()));
    assert!(screen.contains(&"Worked 09:00–11:00".to_owned()), "{screen:#?}");
}

#[test]
fn another_day_is_loaded_and_today_moves_on_at_midnight() {
    let (mut app, requests) = app();
    press(&mut app, "2");
    app.set_now(at(24, 1));
    assert_eq!(app.day.to_string(), "2026-03-05");
    press(&mut app, "hh");
    assert_eq!(app.day.to_string(), "2026-03-03");
    app.set_now(at(48, 1));
    assert_eq!(app.day.to_string(), "2026-03-03");
    assert_eq!(requests.try_iter().count(), 3);
    // The reply for the other day is not taken for this one.
    app.on_reply(Reply { changed: None, latest: Ok(snapshot()) });
    assert!(app.day_rows().is_none());
    assert!(screen(&app, 80, 24).contains(&"Loading…".to_owned()));
}

#[test]
fn problems_with_the_server_are_shown() {
    let (mut app, _requests) = app();
    app.on_reply(Reply { changed: None, latest: Err(anyhow::anyhow!("no route")) });
    let lines = screen(&app, 120, 20);
    assert!(lines[0].contains("Can't reach the server"));
    assert!(lines[3].contains("Task a"));
}

#[test]
fn any_size_of_terminal_can_be_drawn_on() {
    let (mut app, _requests) = app();
    for view in [View::Board, View::Day] {
        app.view = view;
        for (width, height) in [(1, 1), (5, 3), (30, 8), (41, 9), (300, 80)] {
            for help in [false, true] {
                app.help = help;
                screen(&app, width, height);
                press(&mut app, if help { "xa" } else { "a" });
                screen(&app, width, height);
            }
        }
    }
}

fn enter(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn control(app: &mut App, key: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::CONTROL));
}

/// The changes among the requests so far.
fn changes(requests: &Receiver<Request>) -> Vec<Change> {
    let change = |request| match request {
        Request::Change(change, _) => Some(change),
        Request::Load(_) => None,
    };
    requests.try_iter().filter_map(change).collect()
}

fn answer(app: &mut App, change: Change, result: anyhow::Result<()>, latest: Snapshot) {
    app.on_reply(Reply { changed: Some((change, result)), latest: Ok(latest) });
}

#[test]
fn moving_twice_quickly_moves_two_columns() {
    let (mut app, requests) = app();
    press(&mut app, "LL");
    assert_eq!((selected(&app), app.cursor.column.as_str()), ("a", "done"));
    let changes = changes(&requests);
    let columns: Vec<_> = changes.iter().map(|c| match c { Change::Move { column, lane: None, .. } => column.as_deref(), _ => None }).collect();
    assert_eq!(columns, [Some("doing"), Some("done")]);

    // The board between the two moves isn't shown.
    let mut changes = changes.into_iter();
    answer(&mut app, changes.next().unwrap(), Ok(()), snapshot());
    assert_eq!(app.cursor.column, "done");
    press(&mut app, "q");
    assert!(!app.is_over(), "not saved yet");
    // A failure is shown instead of quitting, with the task back in its place.
    answer(&mut app, changes.next().unwrap(), Err(Refusal::NoPlace.into()), snapshot());
    assert!(!app.is_over());
    assert_eq!(app.cursor.column, "todo");
    assert!(screen(&app, 100, 20)[19].starts_with("Your last change wasn't saved. Its swimlane"));
    press(&mut app, "q");
    assert!(app.is_over());
}

#[test]
fn a_task_is_added_where_the_cursor_is() {
    let (mut app, requests) = app();
    press(&mut app, "jjl");
    press(&mut app, "a");
    enter(&mut app, KeyCode::Enter);
    assert!(screen(&app, 90, 24).iter().any(|line| line.contains("Give it a title.")));
    // Keys that do something elsewhere are text here.
    press(&mut app, "Buy q");
    app.on_paste("uite\r\na lot");
    for _ in 0..5 {
        enter(&mut app, KeyCode::Tab);
    }
    press(&mut app, "2026-3-9 9:30");
    enter(&mut app, KeyCode::Enter);
    let mut sent = changes(&requests);
    let Some(Change::Save { opened: None, edited }) = sent.pop() else { panic!("{sent:?}") };
    assert_eq!((edited.title.as_str(), edited.context_id.as_str(), edited.status.as_str()), ("Buy quite a lot", "home", "doing"));
    assert_eq!((edited.due_date.as_deref(), edited.due_time.as_deref()), (Some("2026-03-09"), Some("09:30")));

    // The form is there until it is saved, and can be saved again if that fails.
    let change = Change::Save { opened: None, edited: edited.clone() };
    answer(&mut app, change.clone(), Err(anyhow::anyhow!("no route")), snapshot());
    assert!(screen(&app, 90, 24).iter().any(|line| line.contains("no route")));
    enter(&mut app, KeyCode::Enter);
    assert!(matches!(&changes(&requests)[..], [Change::Save { edited: again, .. }] if again.id == edited.id));
    let mut latest = snapshot();
    change.apply(&mut latest.board).unwrap();
    answer(&mut app, change, Ok(()), latest);
    assert!(app.form.is_none());
    assert_eq!(selected(&app), edited.id);
}

#[test]
fn an_edit_that_clashes_can_be_saved_again() {
    let (mut app, requests) = app();
    press(&mut app, "e!");
    enter(&mut app, KeyCode::Enter);
    let mut latest = snapshot();
    latest.board.tasks[0].title = "Theirs".into();
    latest.board.tasks[0].description = "More".into();
    let change = changes(&requests).remove(0);
    let refusal = change.apply(&mut latest.board).unwrap_err();
    answer(&mut app, change, Err(refusal.into()), latest.clone());
    let shown = screen(&app, 90, 24);
    assert!(shown.iter().any(|line| line.contains("Also changed elsewhere: title.")), "{shown:#?}");
    assert!(shown.iter().any(|line| line.contains("Description  More")), "{shown:#?}");

    enter(&mut app, KeyCode::Enter);
    changes(&requests).remove(0).apply(&mut latest.board).unwrap();
    let task = &latest.board.tasks[0];
    assert_eq!((task.title.as_str(), task.description.as_str()), ("Task a!", "More"));
}

#[test]
fn a_form_with_changes_isnt_closed_by_accident() {
    let (mut app, requests) = app();
    press(&mut app, "e");
    enter(&mut app, KeyCode::Esc);
    assert!(app.form.is_none());
    press(&mut app, "ex");
    enter(&mut app, KeyCode::Esc);
    press(&mut app, "y");
    enter(&mut app, KeyCode::Esc);
    assert!(app.form.is_some());
    enter(&mut app, KeyCode::Esc);
    assert!(app.form.is_none());
    assert!(changes(&requests).is_empty());
}

#[test]
fn deleting_and_archiving_ask_first() {
    let (mut app, requests) = app();
    press(&mut app, "d");
    assert!(screen(&app, 100, 20)[19].starts_with("Delete this task? y yes, any other key no: Task a"));
    press(&mut app, "nxq");
    assert!(changes(&requests).is_empty() && !app.is_over());
    press(&mut app, "dyxy");
    assert!(matches!(&changes(&requests)[..], [Change::Delete { task_id: a }, Change::Archive { task_id: b }] if a == "a" && b == "b"));
    assert_eq!(selected(&app), "nothing");
}

#[test]
fn a_task_goes_in_and_out_of_the_sprint() {
    let (mut app, requests) = app();
    press(&mut app, "ss");
    let is_in: Vec<_> = changes(&requests).iter().map(|c| matches!(c, Change::Sprint { is_in: true, .. })).collect();
    assert_eq!(is_in, [true, false]);
}

#[test]
fn going_on_working_calls_off_quitting() {
    let (mut app, requests) = app();
    press(&mut app, "Lq");
    assert!(screen(&app, 100, 20)[0].contains("Quitting once everything is saved"));
    press(&mut app, "aNew");
    answer(&mut app, changes(&requests).remove(0), Ok(()), snapshot());
    assert!(!app.is_over() && app.form.is_some());
}

#[test]
fn without_a_connection_the_board_shows_what_is_saved() {
    let (mut app, requests) = app();
    press(&mut app, "LjL");
    let mut changes = changes(&requests).into_iter();
    let offline = || Err(anyhow::anyhow!("no route"));
    app.on_reply(Reply { changed: Some((changes.next().unwrap(), Ok(()))), latest: offline() });
    app.on_reply(Reply { changed: Some((changes.next().unwrap(), Err(anyhow::anyhow!("no route")))), latest: offline() });
    let columns: Vec<_> = app.board().unwrap().tasks.iter().map(|t| t.status.as_str()).collect();
    assert_eq!(columns[..3], ["doing", "todo", "doing"]);
}

#[test]
fn control_keys_in_the_form_lose_nothing_stored() {
    let (mut app, requests) = app();
    let mut latest = snapshot();
    latest.board.tasks[0].description = "One\nTwo".into();
    app.on_reply(Reply { changed: None, latest: Ok(latest) });
    press(&mut app, "e");
    enter(&mut app, KeyCode::Tab);
    for key in ['u', 'z', 'z'] {
        control(&mut app, key);
    }
    press(&mut app, "0");
    control(&mut app, 'j');
    control(&mut app, 's');
    let [Change::Save { edited, .. }] = &changes(&requests)[..] else { panic!() };
    assert_eq!(edited.description, "0\nOne\nTwo");
}

#[test]
fn the_hours_reach_until_now() {
    let (mut app, _requests) = app();
    app.set_now(at(22, 30));
    press(&mut app, "2");
    let screen = screen(&app, 120, 24);
    assert!(screen[2].contains("22:00"), "{}", screen[2]);
    assert!(screen.iter().any(|line| line.contains("Task b") && line.contains('│')));
}

#[test]
fn odd_dates_can_be_shown() {
    let (mut app, _requests) = app();
    let mut latest = snapshot();
    for (task, due) in latest.board.tasks.iter_mut().zip(["+262142-12-31", "next week", ""]) {
        task.due_date = Some(due.into());
        task.start_date = Some(due.into());
    }
    app.on_reply(Reply { changed: None, latest: Ok(latest) });
    screen(&app, 90, 24);
    press(&mut app, "2");
    screen(&app, 90, 24);
}
