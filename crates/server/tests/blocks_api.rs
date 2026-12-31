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

    let moved = send(&t, "PATCH", &url, json!({ "time": nine_to_ten() })).await.json();
    assert_eq!((&moved["title"], &moved["time"]), (&json!("Hike"), &nine_to_ten()));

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
