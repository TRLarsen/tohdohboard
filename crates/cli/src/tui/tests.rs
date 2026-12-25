//! Tests that press keys and look at the screen.

use crate::tui::app::{App, View};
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
    app.on_reply(Reply { latest: Ok(snapshot()) });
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
    app.on_reply(Reply { latest: Ok(latest) });
    assert_eq!((selected(&app), app.cursor.row), ("b", 0));
    let mut latest = snapshot();
    latest.board.tasks.remove(1);
    app.on_reply(Reply { latest: Ok(latest) });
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
    app.on_reply(Reply { latest: Ok(snapshot()) });
    assert!(app.day_rows().is_none());
    assert!(screen(&app, 80, 24).contains(&"Loading…".to_owned()));
}

#[test]
fn problems_with_the_server_are_shown() {
    let (mut app, _requests) = app();
    app.on_reply(Reply { latest: Err(anyhow::anyhow!("no route")) });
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
            }
        }
    }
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
    app.on_reply(Reply { latest: Ok(latest) });
    screen(&app, 90, 24);
    press(&mut app, "2");
    screen(&app, 90, 24);
}
