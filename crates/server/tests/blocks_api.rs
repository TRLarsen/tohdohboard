//! Time blocks over HTTP.

mod common;

use axum::http::StatusCode;
use common::{Response, TestApp};
use serde_json::{Value, json};

fn fixed(start: &str, end: &str) -> Value {
    json!({ "kind": "fixed", "start": start, "end": end, "timeZone": "America/Denver" })
}

fn nine_to_ten() -> Value {
    fixed("2026-01-05T09:00:00-07:00", "2026-01-05T10:00:00-07:00")
}

async fn send(t: &TestApp, method: &str, uri: &str, body: Value) -> Response {
    t.send(method, uri, &[], Some(body)).await
}

async fn add(t: &TestApp, body: Value) -> Value {
    let res = send(t, "POST", "/api/blocks", body).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json()
}

/// The titles of the blocks in a period.
async fn titles(t: &TestApp, start: &str, end: &str) -> Vec<String> {
    let res = t.get(&format!("/api/blocks?start={start}&end={end}")).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    let blocks = res.json()["blocks"].clone();
    blocks.as_array().unwrap().iter().map(|b| b["title"].as_str().unwrap().to_owned()).collect()
}

const MONDAY: (&str, &str) = ("2026-01-05T00:00:00-07:00", "2026-01-06T00:00:00-07:00");

#[tokio::test]
async fn a_task_can_have_several_blocks_that_outlive_it() {
    let t = TestApp::new("");
    let board = json!({ "tasks": [{ "id": "a", "title": "Essay", "status": "todo" }] });
    send(&t, "PUT", "/api/data", board).await;
    let block = add(&t, json!({ "taskId": "a", "title": "ignored", "time": nine_to_ten() })).await;
    assert_eq!((&block["title"], &block["taskId"]), (&json!("Essay"), &json!("a")));
    add(&t, json!({ "taskId": "a", "time": { "kind": "loose", "date": "2026-01-05", "part": "evening" } })).await;

    send(&t, "PUT", "/api/data", json!({ "tasks": [] })).await;
    assert_eq!(titles(&t, MONDAY.0, MONDAY.1).await, ["Essay", "Essay"]);
    let res = send(&t, "POST", "/api/blocks", json!({ "taskId": "a", "time": nine_to_ten() })).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn only_blocks_in_the_period_are_returned() {
    let t = TestApp::new("");
    let loose = |date: &str| json!({ "kind": "loose", "date": date, "part": "any" });
    for (title, time) in [
        ("ends at midnight", fixed("2026-01-04T23:00:00-07:00", "2026-01-05T00:00:00-07:00")),
        ("over midnight", fixed("2026-01-04T23:00:00-07:00", "2026-01-05T01:00:00-07:00")),
        // The same day, given in another time zone.
        ("other offset", fixed("2026-01-06T06:00:00+00:00", "2026-01-06T06:30:00+00:00")),
        ("next day", fixed("2026-01-06T00:00:00-07:00", "2026-01-06T01:00:00-07:00")),
        ("loose", loose("2026-01-05")),
        ("loose before", loose("2026-01-04")),
        ("loose after", loose("2026-01-06")),
    ] {
        add(&t, json!({ "title": title, "time": time })).await;
    }
    assert_eq!(titles(&t, MONDAY.0, MONDAY.1).await, ["over midnight", "other offset", "loose"]);

    for query in ["", "?start=2026-01-05&end=2026-01-06", "?start=2026-01-05T00:00:00Z&end=2027-01-05T00:00:00Z", "?start=2026-01-05T00:00:00Z&end=2026-01-05T00:00:00Z"] {
        let status = t.get(&format!("/api/blocks{query}")).await.status;
        assert!(status.is_client_error(), "{query}: {status}");
    }
}

#[tokio::test]
async fn blocks_can_be_moved_renamed_and_deleted() {
    let t = TestApp::new("");
    let block = add(&t, json!({ "title": " Hike ", "time": { "kind": "loose", "date": "2026-01-10", "part": "afternoon" } })).await;
    assert_eq!(block["title"], "Hike");
    let url = format!("/api/blocks/{}", block["id"].as_str().unwrap());

    let moved = send(&t, "PATCH", &url, json!({ "time": nine_to_ten(), "note": "With water " })).await.json();
    assert_eq!((&moved["title"], &moved["time"], &moved["note"]), (&json!("Hike"), &nine_to_ten(), &json!("With water")));

    for body in [
        json!({ "title": "" }),
        json!({ "title": "x", "time": fixed("2026-01-05T10:00:00-07:00", "2026-01-05T09:00:00-07:00") }),
        json!({ "time": fixed("2026-01-05T10:00:00", "2026-01-05T11:00:00") }),
        json!({ "time": fixed("2026-01-05T10:00:00Z", "2026-01-07T11:00:00Z") }),
        json!({ "time": { "kind": "loose", "date": "2026-02-30", "part": "any" } }),
        json!({ "taskId": "a" }),
    ] {
        let res = send(&t, "PATCH", &url, body.clone()).await;
        assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    assert_eq!(titles(&t, MONDAY.0, MONDAY.1).await, ["Hike"]);

    assert_eq!(t.send("DELETE", &url, &[], None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(t.send("DELETE", &url, &[], None).await.status, StatusCode::NOT_FOUND);
    assert_eq!(send(&t, "PATCH", &url, json!({})).await.status, StatusCode::NOT_FOUND);
}

/// The start of each block with this title in a period.
async fn starts(t: &TestApp, title: &str, start: &str, end: &str) -> Vec<String> {
    let blocks = t.get(&format!("/api/blocks?start={start}&end={end}")).await.json()["blocks"].clone();
    let named = blocks.as_array().unwrap().iter().filter(|b| b["title"] == title).cloned().collect::<Vec<_>>();
    named.iter().map(|b| b["time"]["start"].as_str().or(b["time"]["date"].as_str()).unwrap().to_owned()).collect()
}

const WEEK: (&str, &str) = ("2026-01-04T00:00:00-07:00", "2026-01-11T00:00:00-07:00");

async fn add_class(t: &TestApp, days: Value) -> String {
    let block = add(t, json!({ "title": "Class", "time": nine_to_ten(), "repeat": { "days": days } })).await;
    format!("/api/blocks/{}", block["id"].as_str().unwrap())
}

#[tokio::test]
async fn repeating_blocks_keep_their_local_time() {
    let t = TestApp::new("");
    // Starts on the first of its days, and lasts over midnight.
    let sleep = fixed("2026-03-06T23:00:00-07:00", "2026-03-07T07:00:00-07:00");
    let block = add(&t, json!({ "title": "Sleep", "time": sleep, "repeat": { "days": ["sun", "sat", "sun"], "until": "2026-03-14" } })).await;
    assert_eq!(block["repeat"], json!({ "days": ["sat", "sun"], "until": "2026-03-14" }));
    assert_eq!(block["time"], fixed("2026-03-07T23:00:00-07:00", "2026-03-08T07:00:00-06:00"));
    assert_eq!(
        starts(&t, "Sleep", "2026-03-01T00:00:00-07:00", "2026-04-01T00:00:00-06:00").await,
        ["2026-03-07T23:00:00-07:00", "2026-03-08T23:00:00-06:00", "2026-03-14T23:00:00-06:00"]
    );
    // It is still running the next morning.
    let sunday = ("2026-03-08T00:00:00-07:00", "2026-03-08T12:00:00-06:00");
    assert_eq!(starts(&t, "Sleep", sunday.0, sunday.1).await, ["2026-03-07T23:00:00-07:00"]);

    // 2:30 doesn't exist on the day the clocks go forward.
    let night = fixed("2026-03-07T02:30:00-07:00", "2026-03-07T03:00:00-07:00");
    add(&t, json!({ "title": "Backup", "time": night, "repeat": { "days": ["sat", "sun"] } })).await;
    let res = t.get(&format!("/api/blocks?start={}&end={}", sunday.0, sunday.1)).await.json();
    let backup = res["blocks"].as_array().unwrap().iter().find(|b| b["title"] == "Backup").unwrap().clone();
    assert_eq!(backup["time"], fixed("2026-03-08T03:30:00-06:00", "2026-03-08T04:00:00-06:00"));

    let loose = json!({ "kind": "loose", "date": "2026-01-05", "part": "morning" });
    add(&t, json!({ "title": "Tidy up", "time": loose, "repeat": { "days": ["sat"] } })).await;
    assert_eq!(starts(&t, "Tidy up", WEEK.0, WEEK.1).await, ["2026-01-10"]);
}

#[tokio::test]
async fn one_entry_of_a_repeating_block_can_be_changed_or_deleted() {
    let t = TestApp::new("");
    let url = add_class(&t, json!(["mon", "wed", "fri"])).await;

    let later = fixed("2026-01-07T14:00:00-07:00", "2026-01-07T15:00:00-07:00");
    let moved = send(&t, "PATCH", &format!("{url}?date=2026-01-07&scope=one"), json!({ "time": later })).await.json();
    assert_eq!((&moved["time"], &moved["repeat"]), (&later, &Value::Null));
    assert_eq!(t.send("DELETE", &format!("{url}?date=2026-01-05&scope=one"), &[], None).await.status, StatusCode::NO_CONTENT);

    assert_eq!(starts(&t, "Class", WEEK.0, WEEK.1).await, ["2026-01-09T09:00:00-07:00", "2026-01-07T14:00:00-07:00"]);
    assert_eq!(starts(&t, "Class", "2026-01-11T00:00:00-07:00", "2026-01-18T00:00:00-07:00").await.len(), 3);

    for (query, body, status) in [
        ("", json!({}), StatusCode::UNPROCESSABLE_ENTITY),
        ("?date=2026-01-09", json!({}), StatusCode::UNPROCESSABLE_ENTITY),
        ("?date=2026-01-09&scope=one", json!({ "repeat": { "days": ["tue"] } }), StatusCode::UNPROCESSABLE_ENTITY),
        ("?date=2026-01-09&scope=later", json!({ "repeat": { "days": ["fri"], "until": "2026-01-08" } }), StatusCode::UNPROCESSABLE_ENTITY),
        ("?date=2026-01-07&scope=one", json!({}), StatusCode::NOT_FOUND),
        ("?date=2026-01-08&scope=one", json!({}), StatusCode::NOT_FOUND),
    ] {
        assert_eq!(send(&t, "PATCH", &format!("{url}{query}"), body).await.status, status, "{query}");
    }
}

#[tokio::test]
async fn later_entries_change_without_the_earlier_ones() {
    let t = TestApp::new("");
    let url = add_class(&t, json!(["mon", "tue"])).await;
    let both = ("2026-01-05T00:00:00-07:00", "2026-01-19T00:00:00-07:00");
    t.send("DELETE", &format!("{url}?date=2026-01-06&scope=one"), &[], None).await;

    // From the 13th on, the Tuesdays are on Thursday afternoon.
    let time = fixed("2026-01-15T14:00:00-07:00", "2026-01-15T15:00:00-07:00");
    let changed = send(&t, "PATCH", &format!("{url}?date=2026-01-13&scope=later"), json!({ "time": time, "title": "Lab" })).await.json();
    assert_eq!(changed["repeat"], json!({ "days": ["mon", "thu"] }));
    assert_eq!(starts(&t, "Class", both.0, both.1).await, ["2026-01-05T09:00:00-07:00", "2026-01-12T09:00:00-07:00"]);
    assert_eq!(starts(&t, "Lab", both.0, both.1).await, ["2026-01-15T14:00:00-07:00"]);

    // From its first entry on, the block itself changes, and can stop repeating.
    let lab = format!("/api/blocks/{}", changed["id"].as_str().unwrap());
    let once = send(&t, "PATCH", &format!("{lab}?date=2026-01-15&scope=later"), json!({ "repeat": { "days": [] } })).await.json();
    assert_eq!((&once["id"], &once["repeat"]), (&changed["id"], &Value::Null));

    // Deleting from the first entry on deletes the block.
    assert_eq!(t.send("DELETE", &format!("{url}?date=2026-01-05&scope=later"), &[], None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(t.send("DELETE", &url, &[], None).await.status, StatusCode::NOT_FOUND);

    // A block can start to repeat.
    let daily = json!({ "repeat": { "days": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"], "until": "2026-01-17" } });
    send(&t, "PATCH", &lab, daily).await;
    assert_eq!(starts(&t, "Lab", both.0, both.1).await.len(), 3);
}

#[tokio::test]
async fn blocks_can_repeat_every_second_week() {
    let t = TestApp::new("");
    // From a Wednesday on, so the Monday of that week has passed.
    let time = fixed("2026-01-07T09:00:00-07:00", "2026-01-07T10:00:00-07:00");
    let repeat = json!({ "days": ["mon", "wed"], "weeks": 2 });
    let block = add(&t, json!({ "title": "Class", "time": time, "repeat": repeat })).await;
    assert_eq!(block["repeat"], repeat);
    let url = format!("/api/blocks/{}", block["id"].as_str().unwrap());
    let days = async |title: &str| -> Vec<String> {
        let all = starts(&t, title, "2026-01-01T00:00:00-07:00", "2026-02-20T00:00:00-07:00").await;
        all.iter().map(|s| s[5..10].to_owned()).collect()
    };
    assert_eq!(days("Class").await, ["01-07", "01-19", "01-21", "02-02", "02-04", "02-16", "02-18"]);

    // The weeks stay the same if later ones change, or the first is deleted.
    let changed = send(&t, "PATCH", &format!("{url}?date=2026-02-04&scope=later"), json!({ "title": "Lab" })).await.json();
    let lab = format!("/api/blocks/{}", changed["id"].as_str().unwrap());
    t.send("DELETE", &format!("{url}?date=2026-01-07&scope=one"), &[], None).await;
    assert_eq!(days("Class").await, ["01-19", "01-21", "02-02"]);
    assert_eq!(days("Lab").await, ["02-04", "02-16", "02-18"]);

    // Moved by a week, it is in the other weeks.
    let time = fixed("2026-01-26T09:00:00-07:00", "2026-01-26T10:00:00-07:00");
    send(&t, "PATCH", &format!("{url}?date=2026-01-19&scope=later"), json!({ "time": time, "title": "Moved" })).await;
    assert_eq!(days("Moved").await, ["01-26", "01-28"]);

    // Other days don't change which weeks it is in.
    let repeat = json!({ "days": ["mon"], "weeks": 2 });
    let changed = send(&t, "PATCH", &format!("{lab}?date=2026-02-04&scope=later"), json!({ "repeat": repeat })).await.json();
    assert_eq!(changed["time"]["start"], "2026-02-16T09:00:00-07:00");
    assert_eq!(days("Class").await, Vec::<String>::new());
}

#[tokio::test]
async fn blocks_can_repeat_every_month() {
    let t = TestApp::new("");
    let time = fixed("2026-01-31T09:00:00-07:00", "2026-01-31T10:00:00-07:00");
    let block = add(&t, json!({ "title": "Budget", "time": time, "repeat": { "days": [], "monthDay": 31 } })).await;
    let url = format!("/api/blocks/{}", block["id"].as_str().unwrap());
    let days = async |title: &str| -> Vec<String> {
        let all = starts(&t, title, "2026-01-20T00:00:00-07:00", "2026-04-29T00:00:00-06:00").await;
        let rest = starts(&t, title, "2026-04-29T00:00:00-06:00", "2026-07-01T00:00:00-06:00").await;
        all.iter().chain(&rest).map(|s| s[5..16].to_owned()).collect()
    };
    let all = ["01-31T09:00", "02-28T09:00", "03-31T09:00", "04-30T09:00", "05-31T09:00", "06-30T09:00"];
    assert_eq!(days("Budget").await, all);

    // Later ones that begin in a short month still are on the 31st.
    send(&t, "PATCH", &format!("{url}?date=2026-02-28&scope=later"), json!({ "title": "Bills" })).await;
    assert_eq!((days("Budget").await, days("Bills").await), (vec!["01-31T09:00".to_owned()], all[1..].iter().map(|s| (*s).to_owned()).collect()));

    // Moving an entry moves the later ones to that day of the month.
    let time = fixed("2026-01-30T09:00:00-07:00", "2026-01-30T10:00:00-07:00");
    let moved = send(&t, "PATCH", &format!("{url}?date=2026-01-31&scope=later"), json!({ "time": time })).await.json();
    assert_eq!(moved["repeat"], json!({ "days": [], "monthDay": 30, "until": "2026-02-27" }));

    let monthly = json!({ "repeat": { "days": [], "monthDay": 1 } });
    let begun = send(&t, "PATCH", &format!("{url}?date=2026-01-30&scope=later"), monthly).await.json();
    assert_eq!(begun["time"]["start"], "2026-02-01T09:00:00-07:00");

    for repeat in [json!({ "days": [], "monthDay": 32 }), json!({ "days": [], "monthDay": 0 }), json!({ "weeks": 2 }), json!({ "monthDay": 1, "days": ["mon"] }), json!({ "days": ["mon"], "weeks": 0 })] {
        let body = json!({ "title": "x", "time": nine_to_ten(), "repeat": repeat });
        assert_eq!(send(&t, "POST", "/api/blocks", body).await.status, StatusCode::UNPROCESSABLE_ENTITY, "{repeat}");
    }
}

#[tokio::test]
async fn worked_time_follows_the_chosen_column() {
    let t = TestApp::new("");
    let line = |at: &str, from: &str, to: &str| {
        json!({ "at": at, "taskId": "a", "from": { "status": from }, "to": { "status": to } }).to_string()
    };
    let history = [line("2026-01-05T16:00:00.000Z", "todo", "doing"), line("2026-01-05T17:00:00.000Z", "doing", "review")];
    let uri = format!("/api/worked?start={}&end={}", MONDAY.0, MONDAY.1);
    assert_eq!(t.get(&uri).await.json(), json!({ "sessions": [] }));

    std::fs::write(t.path("moves.jsonl"), history.join("\n")).unwrap();
    let (start, end) = ("2026-01-05T16:00:00.000Z", "2026-01-05T17:00:00.000Z");
    let part = json!({ "start": start, "end": end, "splitBetween": 1 });
    let session = json!({ "id": format!("a@{start}"), "taskId": "a", "start": start, "end": end, "edited": false, "parts": [part] });
    assert_eq!(t.get(&uri).await.json(), json!({ "sessions": [session] }));

    send(&t, "PATCH", "/api/planning/settings", json!({ "workColumn": "review" })).await;
    let sessions = t.get(&uri).await.json()["sessions"].clone();
    assert_eq!((&sessions[0]["start"], &sessions[0]["end"], &sessions[1]), (&json!(end), &Value::Null, &Value::Null));
}

#[tokio::test]
async fn worked_time_can_be_corrected() {
    let t = TestApp::new("");
    send(&t, "PUT", "/api/data", json!({ "tasks": [{ "id": "a", "status": "doing" }, { "id": "b", "status": "todo" }] })).await;
    // Left in the column over night.
    let history = json!({ "at": "2026-01-05T16:00:00.000Z", "taskId": "a", "from": { "status": "todo" }, "to": { "status": "doing" } });
    std::fs::write(t.path("moves.jsonl"), history.to_string()).unwrap();
    let worked = async || {
        let sessions = t.get(&format!("/api/worked?start={}&end={}", MONDAY.0, MONDAY.1)).await.json()["sessions"].clone();
        sessions.as_array().unwrap().clone()
    };
    let hours = |sessions: &[Value]| -> Vec<String> {
        let hour = |time: &Value| time.as_str().map_or("now".to_owned(), |t| t[11..16].to_owned());
        sessions.iter().map(|s| format!("{} {}-{}", s["taskId"].as_str().unwrap(), hour(&s["start"]), hour(&s["end"]))).collect()
    };
    let uri = |session: &Value| format!("/api/worked/{}", session["id"].as_str().unwrap());
    let recorded = uri(&worked().await[0]);

    // It still goes on if only the start is corrected.
    assert_eq!(send(&t, "PATCH", &recorded, json!({ "start": "2026-01-05T08:30:00-07:00" })).await.status, StatusCode::NO_CONTENT);
    assert_eq!(hours(&worked().await), ["a 15:30-now"]);
    assert_eq!(send(&t, "PATCH", &recorded, json!({ "end": "2026-01-05T11:00:00-07:00" })).await.status, StatusCode::NO_CONTENT);

    let new = |task: &str, start: &str, end: &str| json!({ "taskId": task, "start": start, "end": end });
    let res = send(&t, "POST", "/api/worked", new("b", "2026-01-05T17:00:00Z", "2026-01-05T19:00:00Z")).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.text);
    let sessions = worked().await;
    assert_eq!(hours(&sessions), ["a 15:30-18:00", "b 17:00-19:00"]);
    assert_eq!(sessions[0]["parts"][1]["splitBetween"], 2);

    for refused in [
        new("gone", "2026-01-05T20:00:00Z", "2026-01-05T21:00:00Z"),
        new("b", "2026-01-05T18:00:00Z", "2026-01-05T21:00:00Z"),
        new("b", "2026-01-05T21:00:00Z", "2026-01-05T20:00:00Z"),
        new("b", "2026-01-05T20:00:00Z", "2999-01-05T21:00:00Z"),
    ] {
        assert_eq!(send(&t, "POST", "/api/worked", refused).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    for session in &sessions {
        assert_eq!(t.send("DELETE", &uri(session), &[], None).await.status, StatusCode::NO_CONTENT);
    }
    assert_eq!(worked().await, Vec::<Value>::new());
    assert_eq!(t.send("DELETE", &uri(&sessions[1]), &[], None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn blocks_can_focus_swimlanes() {
    let t = TestApp::new("");
    let board = json!({ "tasks": [{ "id": "a", "title": "Essay", "contextId": "school" }], "contexts": [{ "id": "work" }, { "id": "school" }] });
    send(&t, "PUT", "/api/data", board).await;
    assert_eq!(t.get("/api/focus").await.json(), json!({ "contextIds": [], "reasons": [] }));

    let hours_from_now = |hours: i64| (chrono::Utc::now() + chrono::Duration::hours(hours)).to_rfc3339();
    let end = hours_from_now(1);
    let time = fixed(&hours_from_now(-1), &end);
    let block = add(&t, json!({ "title": "Job", "time": time, "contextIds": ["work", "work"] })).await;
    assert_eq!(block["contextIds"], json!(["work"]));
    assert_eq!(t.get("/api/focus").await.json(), json!({ "contextIds": ["work"], "reasons": [{ "title": "Job", "end": end }] }));

    let url = format!("/api/blocks/{}", block["id"].as_str().unwrap());
    send(&t, "PATCH", &url, json!({ "title": "Study" })).await;
    let changed = send(&t, "PATCH", &url, json!({ "contextIds": ["school"] })).await.json();
    assert_eq!((&changed["title"], &changed["contextIds"]), (&json!("Study"), &json!(["school"])));
    assert_eq!(send(&t, "PATCH", &url, json!({ "contextIds": ["gone"] })).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    // A client that doesn't know yet that a swimlane was deleted can still save the block.
    send(&t, "PUT", "/api/data", json!({ "tasks": [{ "id": "a", "title": "Essay", "contextId": "school" }], "contexts": [{ "id": "work" }] })).await;
    let changed = send(&t, "PATCH", &url, json!({ "contextIds": ["school", "work"] })).await.json();
    assert_eq!(changed["contextIds"], json!(["work"]));
    send(&t, "PUT", "/api/data", json!({ "tasks": [{ "id": "a", "title": "Essay", "contextId": "school" }], "contexts": [{ "id": "work" }, { "id": "school" }] })).await;
    assert_eq!(send(&t, "PATCH", &url, json!({ "contextIds": [] })).await.json()["contextIds"], Value::Null);
    assert_eq!(t.get("/api/focus").await.json()["contextIds"], json!([]));

    // A block for a task is about the swimlane that the task is in.
    let block = add(&t, json!({ "taskId": "a", "time": time, "contextIds": ["work"] })).await;
    assert_eq!(block["contextIds"], Value::Null);
    assert_eq!(t.get("/api/focus").await.json()["contextIds"], json!(["school"]));
    let url = format!("/api/blocks/{}", block["id"].as_str().unwrap());
    assert_eq!(send(&t, "PATCH", &url, json!({ "contextIds": ["work"] })).await.status, StatusCode::UNPROCESSABLE_ENTITY);
}
