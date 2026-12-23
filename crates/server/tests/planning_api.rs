//! Goals, sprints and the history of task moves over HTTP.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

/// Sends a request that must succeed, and returns the overview it answers with.
async fn ok(t: &TestApp, method: &str, uri: &str, body: Value) -> Value {
    let res = t.send(method, uri, &[], Some(body)).await;
    assert_eq!(res.status, StatusCode::OK, "{method} {uri}: {}", res.text);
    res.json()
}

/// Sends a request that must be turned down with `status`; returns the message.
async fn refused(t: &TestApp, method: &str, uri: &str, body: Value, status: u16) -> String {
    let before = t.get("/api/planning").await.json();
    let res = t.send(method, uri, &[], Some(body)).await;
    assert_eq!(res.status, status, "{method} {uri}: {}", res.text);
    assert_eq!(t.get("/api/planning").await.json(), before);
    res.text
}

async fn save_tasks(t: &TestApp, tasks: Value) {
    let saved = t.send("PUT", "/api/data", &[], Some(json!({ "tasks": tasks }))).await;
    assert_eq!(saved.status, StatusCode::OK);
}

fn task(id: &str, status: &str) -> Value {
    json!({ "id": id, "status": status, "contextId": "work" })
}

fn goal<'a>(overview: &'a Value, title: &str) -> &'a Value {
    let goals = overview["goals"].as_array().unwrap();
    goals.iter().find(|g| g["title"] == title).unwrap()
}

/// Creates a goal and returns its URL and id.
async fn add_goal(t: &TestApp, body: Value) -> (String, String) {
    let title = body["title"].as_str().unwrap().to_owned();
    let id = goal(&ok(t, "POST", "/api/goals", body).await, &title)["id"].as_str().unwrap().to_owned();
    (format!("/api/goals/{id}"), id)
}

/// Starts a sprint and returns its URL.
async fn start_sprint(t: &TestApp) -> String {
    let data = ok(t, "POST", "/api/sprints", json!({ "startDate": "2026-01-05" })).await;
    format!("/api/sprints/{}", data["sprint"]["id"].as_str().unwrap())
}

fn moves(t: &TestApp) -> Vec<Value> {
    let text = std::fs::read_to_string(t.path("moves.jsonl")).unwrap_or_default();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[tokio::test]
async fn starts_empty_without_writing_anything() {
    let t = TestApp::new("");
    let expected = json!({
        "settings": { "goalCap": 3, "sprintDays": 14, "dayHours": 6, "workColumn": "doing" },
        "goals": [], "pastSprints": [], "overGoalCap": false
    });
    assert_eq!(t.get("/api/planning").await.json(), expected);
    assert!(!t.path("planning.json").exists());
}

#[tokio::test]
async fn changing_a_goal_touches_only_the_given_fields() {
    let t = TestApp::new("");
    let body = json!({ "title": " Paper ", "measure": "Submitted", "targetDate": "2026-03-01" });
    let data = ok(&t, "POST", "/api/goals", body).await;
    let id = goal(&data, "Paper")["id"].as_str().unwrap();
    let url = format!("/api/goals/{id}");

    let data = ok(&t, "PATCH", &url, json!({ "targetDate": null, "state": "done" })).await;
    let g = goal(&data, "Paper");
    assert_eq!(g["measure"], "Submitted");
    assert_eq!(g.get("targetDate"), None);
    assert!(g["closedAt"].is_string());

    let data = ok(&t, "PATCH", &url, json!({ "state": "active" })).await;
    assert_eq!(goal(&data, "Paper").get("closedAt"), None);
    // It is stored, not just answered.
    assert_eq!(t.get("/api/planning").await.json(), data);

    for (body, message) in [
        (json!({ "title": " " }), "title"),
        (json!({ "targetDate": "2026-02-30" }), "2026-02-30"),
        (json!({ "target": 0 }), "more than 0"),
        (json!({ "kind": "vision" }), "vision"),
        (json!({ "parentId": "nope" }), "exist"),
        (json!({ "colour": "red" }), "colour"),
    ] {
        let text = refused(&t, "PATCH", &url, body, 422).await;
        assert!(text.contains(message), "{text}");
    }
    refused(&t, "PATCH", "/api/goals/nope", json!({}), 404).await;
    refused(&t, "POST", "/api/goals", json!({ "measure": "x" }), 422).await;

    ok(&t, "DELETE", &url, json!(null)).await;
    refused(&t, "DELETE", &url, json!(null), 404).await;
}

#[tokio::test]
async fn unknown_fields_in_the_file_are_kept() {
    let t = TestApp::new("");
    let (url, _) = add_goal(&t, json!({ "title": "a" })).await;
    let path = t.path("planning.json");
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(doc["formatVersion"], 1);
    doc["future"] = json!(1);
    doc["goals"][0]["future"] = json!(2);
    std::fs::write(&path, doc.to_string()).unwrap();

    ok(&t, "PATCH", &url, json!({ "title": "b" })).await;
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!((&doc["future"], &doc["goals"][0]["future"]), (&json!(1), &json!(2)));
}

#[tokio::test]
async fn goals_nest_but_not_in_a_loop() {
    let t = TestApp::new("");
    let (vision, vision_id) = add_goal(&t, json!({ "title": "vision", "kind": "vision" })).await;
    let (a, a_id) = add_goal(&t, json!({ "title": "a", "parentId": vision_id })).await;
    let (b, b_id) = add_goal(&t, json!({ "title": "b", "parentId": a_id })).await;
    let (_, c_id) = add_goal(&t, json!({ "title": "c", "parentId": b_id })).await;

    refused(&t, "PATCH", &a, json!({ "parentId": a_id }), 422).await;
    refused(&t, "PATCH", &a, json!({ "parentId": c_id }), 422).await;
    refused(&t, "PATCH", &vision, json!({ "parentId": a_id }), 422).await;
    refused(&t, "PATCH", &vision, json!({ "target": 5 }), 422).await;
    refused(&t, "POST", &format!("{vision}/log"), json!({ "date": "2026-01-01", "note": "x" }), 422).await;
    refused(&t, "DELETE", &b, json!(null), 422).await;

    let data = ok(&t, "DELETE", &vision, json!(null)).await;
    assert_eq!(goal(&data, "a").get("parentId"), None);
    assert_eq!(goal(&data, "b")["parentId"], json!(a_id));
}

#[tokio::test]
async fn only_active_top_level_goals_count_towards_the_cap() {
    let t = TestApp::new("");
    let data = ok(&t, "PATCH", "/api/planning/settings", json!({ "goalCap": 1 })).await;
    assert_eq!(data["settings"], json!({ "goalCap": 1, "sprintDays": 14, "dayHours": 6, "workColumn": "doing" }));
    let (_, vision) = add_goal(&t, json!({ "title": "vision", "kind": "vision" })).await;
    let (_, a) = add_goal(&t, json!({ "title": "a", "parentId": vision })).await;
    add_goal(&t, json!({ "title": "part", "parentId": a })).await;
    add_goal(&t, json!({ "title": "someday", "state": "later" })).await;
    assert_eq!(t.get("/api/planning").await.json()["overGoalCap"], false);

    // Going over the cap is allowed.
    let (b, _) = add_goal(&t, json!({ "title": "b" })).await;
    assert_eq!(t.get("/api/planning").await.json()["overGoalCap"], true);
    let data = ok(&t, "PATCH", &b, json!({ "state": "done" })).await;
    assert_eq!(data["overGoalCap"], false);

    refused(&t, "PATCH", "/api/planning/settings", json!({ "goalCap": 0 }), 422).await;
    refused(&t, "PATCH", "/api/planning/settings", json!({ "sprintDays": 0 }), 422).await;
    refused(&t, "PATCH", "/api/planning/settings", json!({ "dayHours": 25 }), 422).await;
    refused(&t, "PATCH", "/api/planning/settings", json!({ "workColumn": " " }), 422).await;
}

#[tokio::test]
async fn progress_comes_from_tasks_then_smaller_goals_then_a_count() {
    let t = TestApp::new("");
    let (url, id) = add_goal(&t, json!({ "title": "g" })).await;
    let mut tasks = vec![task("1", "done"), task("2", "todo"), task("3", "done"), task("4", "doing")];
    for task in &mut tasks {
        task["goalId"] = json!(id);
    }
    save_tasks(&t, json!(tasks)).await;
    // Archived when done: still counts. Archived unfinished: given up.
    ok(&t, "POST", "/api/archive", json!({ "taskIds": ["3", "4"] })).await;
    let data = t.get("/api/planning").await.json();
    assert_eq!(goal(&data, "g")["progress"], json!({ "by": "tasks", "done": 2.0, "total": 3.0 }));

    add_goal(&t, json!({ "title": "p1", "parentId": id, "state": "done" })).await;
    add_goal(&t, json!({ "title": "p2", "parentId": id, "state": "dropped" })).await;
    add_goal(&t, json!({ "title": "p3", "parentId": id })).await;
    let data = t.get("/api/planning").await.json();
    assert_eq!(goal(&data, "g")["progress"], json!({ "by": "goals", "done": 1.0, "total": 2.0 }));

    ok(&t, "PATCH", &url, json!({ "target": 60, "unit": "homes" })).await;
    let log = format!("{url}/log");
    ok(&t, "POST", &log, json!({ "date": "2026-01-09", "amount": 10 })).await;
    let data = ok(&t, "POST", &log, json!({ "date": "2026-01-02", "amount": 4, "note": "x" })).await;
    let g = goal(&data, "g");
    assert_eq!(g["progress"], json!({ "by": "count", "done": 14.0, "total": 60.0 }));
    assert_eq!(g["log"][0]["date"], "2026-01-02");

    let entry = format!("{log}/{}", g["log"][1]["id"].as_str().unwrap());
    let data = ok(&t, "DELETE", &entry, json!(null)).await;
    assert_eq!(goal(&data, "g")["progress"]["done"], 4.0);
    refused(&t, "DELETE", &entry, json!(null), 404).await;
    refused(&t, "POST", &log, json!({ "date": "2026-01-02", "note": " " }), 422).await;
    refused(&t, "POST", &log, json!({ "date": "today", "amount": 1 }), 422).await;
}

#[tokio::test]
async fn sprint_has_the_length_from_the_settings_and_only_one_is_open() {
    let t = TestApp::new("");
    let url = start_sprint(&t).await;
    let sprint = t.get("/api/planning").await.json()["sprint"].clone();
    // Two weeks from Monday to Sunday.
    assert_eq!((&sprint["startDate"], &sprint["endDate"]), (&json!("2026-01-05"), &json!("2026-01-18")));
    refused(&t, "POST", "/api/sprints", json!({ "startDate": "2026-01-19" }), 422).await;

    let data = ok(&t, "PATCH", &url, json!({ "endDate": "2026-01-16", "focus": "Essay" })).await;
    assert_eq!(data["sprint"]["endDate"], "2026-01-16");
    assert_eq!(data["sprint"]["startDate"], "2026-01-05");
    refused(&t, "PATCH", &url, json!({ "endDate": "2026-01-04" }), 422).await;
}

#[tokio::test]
async fn sprint_from_start_to_review() {
    let t = TestApp::new("");
    let ids = ["done", "old", "carry", "back", "drop", "gone"];
    save_tasks(&t, json!(ids.map(|id| task(id, if ["done", "old"].contains(&id) { "done" } else { "todo" })))).await;
    let url = start_sprint(&t).await;
    let add = format!("{url}/tasks");
    ok(&t, "POST", &add, json!({ "taskIds": ids })).await;
    // Adding twice and unknown tasks make no difference.
    let data = ok(&t, "POST", &add, json!({ "taskIds": ["carry", "unknown"] })).await;
    assert_eq!(data["sprint"]["tasks"].as_array().unwrap().len(), 6);

    ok(&t, "POST", "/api/archive", json!({ "taskIds": ["old"] })).await;
    save_tasks(&t, json!(["done", "carry", "back", "drop"].map(|id| task(id, if id == "done" { "done" } else { "doing" })))).await;
    let sprint = t.get("/api/planning").await.json()["sprint"].clone();
    assert_eq!(sprint["doneCount"], 2);
    assert_eq!(sprint["unfinished"], json!(["carry", "back", "drop"]));

    let end = format!("{url}/end");
    let decisions = json!({ "carry": "carryOver", "back": "backlog", "drop": "drop" });
    let text = refused(&t, "POST", &end, json!({ "decisions": { "carry": "backlog" } }), 422).await;
    assert!(text.contains("2 left"), "{text}");
    refused(&t, "POST", &end, json!({ "decisions": decisions }), 422).await;

    let next = json!({ "startDate": "2026-01-19", "focus": "Next" });
    let data = ok(&t, "POST", &end, json!({ "decisions": decisions, "review": "ok", "next": next })).await;
    let past = &data["pastSprints"][0];
    let outcomes: Vec<_> = past["tasks"].as_array().unwrap().iter().map(|t| t["outcome"].clone()).collect();
    assert_eq!(json!(outcomes), json!(["done", "done", "carriedOver", "backlog", "dropped", "dropped"]));
    assert_eq!(past["review"], "ok");
    assert_eq!(data["sprint"]["focus"], "Next");
    assert_eq!(data["sprint"]["unfinished"], json!(["carry"]));
    assert_eq!(data["sprint"]["carried"], json!({ "carry": 1 }));

    // The given-up task can still be restored.
    let archive = t.get("/api/archive").await.json();
    assert_eq!(archive["tasks"][0]["id"], "drop");
    assert_eq!(t.get("/api/data").await.json()["tasks"].as_array().unwrap().len(), 3);

    // An ended sprint can't be changed any more.
    refused(&t, "POST", &add, json!({ "taskIds": ["back"] }), 422).await;
    refused(&t, "POST", &end, json!({}), 422).await;

    let url = format!("/api/sprints/{}", data["sprint"]["id"].as_str().unwrap());
    let data = ok(&t, "POST", &format!("{url}/tasks/remove"), json!({ "taskIds": ["carry"] })).await;
    assert_eq!(data["sprint"]["tasks"], json!([]));
    let data = ok(&t, "POST", &format!("{url}/end"), json!({})).await;
    assert_eq!(data.get("sprint"), None);
}

#[tokio::test]
async fn goals_and_sprints_leave_the_board_version_alone() {
    let t = TestApp::new("");
    save_tasks(&t, json!([task("a", "todo")])).await;
    let before = t.get("/api/data").await.headers["etag"].clone();
    add_goal(&t, json!({ "title": "g" })).await;
    let url = start_sprint(&t).await;
    ok(&t, "POST", &format!("{url}/tasks"), json!({ "taskIds": ["a"] })).await;
    assert_eq!(t.get("/api/data").await.headers["etag"], before);
}

#[tokio::test]
async fn task_moves_are_recorded() {
    let t = TestApp::new("");
    save_tasks(&t, json!([task("a", "todo"), task("b", "todo"), { "title": "no id" }])).await;
    let mut a = task("a", "doing");
    a["title"] = json!("renamed");
    save_tasks(&t, json!([a, task("b", "todo")])).await;
    // Neither a new order nor another field is a move.
    a["title"] = json!("again");
    save_tasks(&t, json!([task("b", "todo"), a])).await;
    ok(&t, "POST", "/api/archive", json!({ "taskIds": ["a"] })).await;
    ok(&t, "POST", "/api/archive/restore", json!({ "taskIds": ["a"] })).await;

    let at = |status: &str| json!({ "status": status, "contextId": "work" });
    let moves = moves(&t);
    let found: Vec<_> = moves.iter().map(|m| (m["taskId"].as_str().unwrap(), m["from"].clone(), m["to"].clone())).collect();
    assert_eq!(found, [
        ("a", json!(null), at("todo")),
        ("b", json!(null), at("todo")),
        ("a", at("todo"), at("doing")),
        ("a", at("doing"), json!(null)),
        ("a", json!(null), at("doing")),
    ]);
    assert!(moves.iter().all(|m| m["at"].as_str().unwrap().ends_with('Z')));
}

#[tokio::test]
async fn a_history_that_cannot_be_written_does_not_stop_a_save() {
    let t = TestApp::new("");
    std::fs::create_dir(t.path("moves.jsonl")).unwrap();
    save_tasks(&t, json!([task("a", "todo")])).await;
    assert_eq!(t.get("/api/data").await.json()["tasks"][0]["id"], "a");
}
