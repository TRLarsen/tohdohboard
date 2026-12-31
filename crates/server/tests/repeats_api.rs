//! Repeating tasks over HTTP. The server uses the real time, so the stored day of
//! a series is moved back to make its next card due.

mod common;

use axum::http::StatusCode;
use common::{Response, TestApp};
use serde_json::{Value, json};

async fn send(t: &TestApp, method: &str, uri: &str, body: Value) -> Response {
    t.send(method, uri, &[], Some(body)).await
}

fn board(status: &str) -> Value {
    json!({
        "tasks": [{ "id": "a", "title": "Report", "status": status, "contextId": "work" }],
        "contexts": [{ "id": "work", "name": "Work" }],
        "columns": [{ "id": "todo", "name": "To Do" }, { "id": "done", "name": "Done" }]
    })
}

fn every_day() -> Value {
    json!({ "repeat": { "days": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] }, "timeZone": "UTC" })
}

fn set_day_back(t: &TestApp) {
    let path = t.path("repeats.json");
    let mut stored: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    stored["series"][0]["day"] = json!("2026-01-05");
    std::fs::write(path, stored.to_string()).unwrap();
}

#[tokio::test]
async fn a_new_card_takes_over_the_sprint_and_the_planned_time() {
    let t = TestApp::new("");
    send(&t, "PUT", "/api/data", board("todo")).await;
    let sprint = send(&t, "POST", "/api/sprints", json!({ "startDate": "2026-01-05" })).await.json();
    let sprint = sprint["sprint"]["id"].as_str().unwrap().to_owned();
    send(&t, "POST", &format!("/api/sprints/{sprint}/tasks"), json!({ "taskIds": ["a"] })).await;
    let time = json!({ "kind": "loose", "date": "2026-01-05", "part": "any" });
    let days = every_day()["repeat"].clone();
    send(&t, "POST", "/api/blocks", json!({ "taskId": "a", "time": time, "repeat": days })).await;

    let set = send(&t, "PUT", "/api/tasks/a/repeat", every_day()).await;
    assert_eq!(set.status, StatusCode::OK, "{}", set.text);
    assert_eq!(set.json()["repeats"][0]["taskId"], "a");

    send(&t, "PUT", "/api/data", board("done")).await;
    set_day_back(&t);
    let loaded = t.get("/api/data").await;
    let tasks = loaded.json()["tasks"].clone();
    assert_eq!((tasks.as_array().unwrap().len(), &tasks[1]["title"], &tasks[1]["status"]), (2, &json!("Report"), &json!("todo")));
    let id = tasks[1]["id"].as_str().unwrap();
    // The version is the one of the board with the new card.
    let version = loaded.headers["etag"].to_str().unwrap();
    let saved = t.send("PUT", "/api/data", &[("if-match", version)], Some(loaded.json())).await;
    assert_eq!(saved.status, StatusCode::OK);

    assert_eq!(t.get("/api/repeats").await.json()["repeats"][0]["taskId"], id);
    let planning = t.get("/api/planning").await.json();
    assert_eq!(planning["sprint"]["tasks"][1]["taskId"], id);
    let blocks: Value = serde_json::from_str(&std::fs::read_to_string(t.path("blocks.json")).unwrap()).unwrap();
    assert_eq!((&blocks["blocks"][0]["taskId"], &blocks["blocks"][1]["taskId"]), (&json!("a"), &json!(id)));
    assert!(blocks["blocks"][0]["repeat"]["until"].as_str() < blocks["blocks"][1]["time"]["date"].as_str());

    // Loading again adds nothing.
    assert_eq!(t.get("/api/data").await.json()["tasks"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn repeating_can_be_stopped() {
    let t = TestApp::new("");
    send(&t, "PUT", "/api/data", board("done")).await;
    send(&t, "PUT", "/api/tasks/a/repeat", every_day()).await;
    set_day_back(&t);
    let stopped = t.send("DELETE", "/api/tasks/a/repeat", &[], None).await;
    assert_eq!(stopped.json(), json!({ "repeats": [] }));
    assert_eq!(t.get("/api/data").await.json()["tasks"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_damaged_file_does_not_block_the_board() {
    let t = TestApp::new("");
    std::fs::write(t.path("repeats.json"), "{").unwrap();
    assert_eq!(send(&t, "PUT", "/api/data", board("done")).await.status, StatusCode::OK);
    assert_eq!(t.get("/api/data").await.status, StatusCode::OK);
    // Nor is it overwritten.
    assert_eq!(send(&t, "PUT", "/api/tasks/a/repeat", every_day()).await.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(std::fs::read_to_string(t.path("repeats.json")).unwrap(), "{");
}
