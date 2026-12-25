//! Reading Google Calendar, against a small imitation of Google.

mod common;

use std::sync::{Arc, Mutex};

use aws_lc_rs::rsa::{KeyPair, KeySize};
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use common::TestApp;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone, Default)]
struct Fake {
    /// The queries for events, and `token` for each request for a token.
    requests: Arc<Mutex<Vec<String>>>,
    public_key: Arc<Mutex<Vec<u8>>>,
    /// If set, every request for events fails with this.
    failure: Arc<Mutex<Option<(u16, &'static str)>>>,
    /// Whether the first token has ended early.
    first_token_ended: Arc<Mutex<bool>>,
    /// Whether requests for a token are never answered.
    hangs: Arc<Mutex<bool>>,
    /// The server's configuration.
    config: Arc<Mutex<String>>,
}

/// Accepts what Google documents: a statement signed with the account's key.
async fn token(State(fake): State<Fake>, body: String) -> Response {
    fake.requests.lock().unwrap().push("token".into());
    let hangs = *fake.hangs.lock().unwrap();
    if hangs {
        std::future::pending::<()>().await;
    }
    let assertion = body
        .strip_prefix("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion=")
        .unwrap();
    let (text, signature) = assertion.rsplit_once('.').unwrap();
    let key = fake.public_key.lock().unwrap().clone();
    let signature = URL_SAFE_NO_PAD.decode(signature).unwrap();
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, key).verify(text.as_bytes(), &signature).unwrap();

    let parts: Vec<Value> = text
        .split('.')
        .map(|p| serde_json::from_slice(&URL_SAFE_NO_PAD.decode(p).unwrap()).unwrap())
        .collect();
    assert_eq!(parts[0], json!({ "alg": "RS256", "typ": "JWT" }));
    assert_eq!(parts[1]["iss"], "robot@example.com");
    assert_eq!(parts[1]["scope"], "https://www.googleapis.com/auth/calendar.events.readonly");
    assert!(parts[1]["aud"].as_str().unwrap().ends_with("/token"));
    assert_eq!(parts[1]["exp"].as_i64().unwrap() - parts[1]["iat"].as_i64().unwrap(), 3600);
    let count = fake.requests.lock().unwrap().iter().filter(|r| *r == "token").count();
    Json(json!({ "access_token": format!("secret{count}"), "expires_in": 3600, "token_type": "Bearer" })).into_response()
}

async fn events(
    State(fake): State<Fake>,
    Path(calendar): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if *fake.first_token_ended.lock().unwrap() && headers["authorization"] == "Bearer secret1" {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    assert!(headers["authorization"].to_str().unwrap().starts_with("Bearer secret"));
    assert_eq!((query["singleEvents"].as_str(), query["orderBy"].as_str()), ("true", "startTime"));
    let page = query.get("pageToken").cloned().unwrap_or_default();
    let request = format!("{calendar} {} {} {page}", query["timeMin"], query["timeMax"]);
    fake.requests.lock().unwrap().push(request.trim_end().into());
    if let Some((status, text)) = *fake.failure.lock().unwrap() {
        return (StatusCode::from_u16(status).unwrap(), text).into_response();
    }
    if calendar != "me@example.com" {
        return (StatusCode::NOT_FOUND, "notFound").into_response();
    }
    let time = |t: &str| json!({ "dateTime": t, "timeZone": "America/Denver" });
    Json(match page.as_str() {
        "" => json!({ "nextPageToken": "2 &", "items": [
            { "id": "w1", "recurringEventId": "w", "status": "confirmed", "eventType": "default", "summary": "Work",
              "start": time("2026-01-05T09:00:00-07:00"), "end": time("2026-01-05T17:00:00-07:00") },
            { "id": "x", "status": "cancelled" },
            { "summary": "No id" },
            { "id": "declined", "summary": "Party", "start": time("2026-01-05T19:00:00-07:00"), "end": time("2026-01-05T20:00:00-07:00"),
              "attendees": [{ "responseStatus": "accepted" }, { "self": true, "responseStatus": "declined" }] },
            { "id": "home", "eventType": "workingLocation", "start": { "date": "2026-01-05" }, "end": { "date": "2026-01-06" } },
        ] }),
        "2 &" => json!({ "items": [
            { "id": "trip", "summary": null, "attendees": [{ "responseStatus": "declined" }, { "self": true, "responseStatus": "accepted" }], "start": { "date": "2026-01-05" }, "end": { "date": "2026-01-08" } },
        ] }),
        other => panic!("page {other}"),
    })
    .into_response()
}

/// Starts the imitation, and a server that reads `calendars` from it.
async fn start(calendars: &[&str]) -> (TestApp, Fake) {
    let fake = Fake::default();
    let key = KeyPair::generate(KeySize::Rsa2048).unwrap();
    *fake.public_key.lock().unwrap() = key.public_key().as_ref().to_vec();
    let app = Router::new()
        .route("/token", post(token))
        .route("/api/calendars/:id/events", get(events))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let keys = tempfile::tempdir().unwrap().keep();
    let key_file = keys.join("key.json");
    let der = aws_lc_rs::encoding::AsDer::<aws_lc_rs::encoding::Pkcs8V1Der>::as_der(&key).unwrap();
    let pem = format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", STANDARD.encode(der.as_ref()));
    let doc = json!({ "client_email": "robot@example.com", "private_key": pem, "token_uri": format!("{url}/token") });
    std::fs::write(&key_file, doc.to_string()).unwrap();
    let config = format!("[google]\nkey_file = {key_file:?}\ncalendars = {calendars:?}\napi_url = \"{url}/api\"");
    fake.config.lock().unwrap().clone_from(&config);
    (TestApp::new(&config), fake)
}

const WEEK: &str = "/api/events?start=2026-01-05T00:00:00-07:00&end=2026-01-12T00:00:00-07:00";

#[tokio::test]
async fn reads_all_pages_and_reuses_the_answer() {
    let (t, fake) = start(&["me@example.com"]).await;
    let data = t.get(WEEK).await.json();
    assert_eq!(data, json!({ "connected": true, "problems": [], "events": [
        { "id": "w1", "calendarId": "me@example.com", "seriesId": "w", "title": "Work", "allDay": false,
          "start": "2026-01-05T09:00:00-07:00", "end": "2026-01-05T17:00:00-07:00" },
        { "id": "trip", "calendarId": "me@example.com", "title": "", "allDay": true,
          "start": "2026-01-05", "end": "2026-01-08" },
    ] }));
    assert_eq!(t.get(WEEK).await.json(), data);
    // Another period reads events again, but doesn't need another token.
    t.get("/api/events?start=2026-01-12T00:00:00Z&end=2026-01-13T00:00:00Z").await;
    assert_eq!(*fake.requests.lock().unwrap(), [
        "token",
        "me@example.com 2026-01-05T07:00:00Z 2026-01-12T07:00:00Z",
        "me@example.com 2026-01-05T07:00:00Z 2026-01-12T07:00:00Z 2 &",
        "me@example.com 2026-01-12T00:00:00Z 2026-01-13T00:00:00Z",
        "me@example.com 2026-01-12T00:00:00Z 2026-01-13T00:00:00Z 2 &",
    ]);
}

#[tokio::test]
async fn one_calendar_that_is_not_shared_does_not_hide_the_others() {
    let (t, _) = start(&["other@example.com", "me@example.com"]).await;
    let data = t.get(WEEK).await.json();
    assert_eq!(data["events"].as_array().unwrap().len(), 2);
    let problem = data["problems"][0].as_str().unwrap();
    assert!(problem.contains("other@example.com") && problem.contains("robot@example.com"), "{problem}");
}

#[tokio::test]
async fn problems_are_explained_without_secrets() {
    let (t, fake) = start(&["me@example.com"]).await;
    *fake.failure.lock().unwrap() = Some((403, "accessNotConfigured"));
    let data = t.get(WEEK).await.json();
    assert!(data["problems"][0].as_str().unwrap().contains("Turn on the Google Calendar API"), "{data}");

    // Google isn't asked again right away.
    let requests = fake.requests.lock().unwrap().len();
    assert_eq!(t.get(WEEK).await.json(), data);
    assert_eq!(fake.requests.lock().unwrap().len(), requests);

    let config = "[google]\nkey_file = \"/nonexistent/key.json\"\ncalendars = [\"a\"]";
    let data = TestApp::new(config).get(WEEK).await.json();
    assert!(data["problems"][0].as_str().unwrap().contains("key file can't be read"), "{data}");
}

#[tokio::test]
async fn without_configuration_nothing_is_connected() {
    let data = TestApp::new("").get(WEEK).await.json();
    assert_eq!(data, json!({ "connected": false, "events": [], "problems": [] }));
}

#[tokio::test]
async fn events_get_their_swimlanes() {
    let (t, fake) = start(&["me@example.com"]).await;
    t.send("PUT", "/api/data", &[], Some(json!({ "tasks": [], "contexts": [{ "id": "research" }] }))).await;
    // Without swimlanes to focus, there is no need to ask Google.
    assert_eq!(t.get("/api/focus").await.json(), json!({ "contextIds": [], "reasons": [] }));
    assert_eq!(fake.requests.lock().unwrap().len(), 0);

    let lanes = |ids: Value| json!({ "calendarId": "me@example.com", "title": "work", "contextIds": ids });
    let put = async |body: Value| t.send("PUT", "/api/events/lanes", &[], Some(body)).await.status;
    assert_eq!(put(lanes(json!(["gone"]))).await, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(put(lanes(json!(["research"]))).await, StatusCode::NO_CONTENT);
    let events = t.get(WEEK).await.json()["events"].clone();
    assert_eq!((&events[0]["contextIds"], &events[1]["contextIds"]), (&json!(["research"]), &Value::Null));

    // The imitation's events are in the past, but now it is asked, and only once.
    t.get("/api/focus").await;
    let requests = fake.requests.lock().unwrap().len();
    assert_eq!(t.get("/api/focus").await.status, StatusCode::OK);
    assert_eq!(fake.requests.lock().unwrap().len(), requests);

    // The swimlane was deleted, and the client may not know yet.
    t.send("PUT", "/api/data", &[], Some(json!({ "tasks": [], "contexts": [{ "id": "home" }] }))).await;
    assert_eq!(put(lanes(json!(["research", "home"]))).await, StatusCode::NO_CONTENT);
    assert_eq!(t.get(WEEK).await.json()["events"][0]["contextIds"], json!(["home"]));
    assert_eq!(put(lanes(json!([]))).await, StatusCode::NO_CONTENT);
    assert_eq!(t.get(WEEK).await.json()["events"][0]["contextIds"], Value::Null);
}

#[tokio::test]
async fn focus_does_not_wait_for_a_slow_calendar() {
    let (t, fake) = start(&["me@example.com"]).await;
    let hour = |hours: i64| (chrono::Utc::now() + chrono::Duration::hours(hours)).to_rfc3339();
    t.send("PUT", "/api/data", &[], Some(json!({ "tasks": [], "contexts": [{ "id": "home" }] }))).await;
    let time = json!({ "kind": "fixed", "start": hour(-1), "end": hour(1), "timeZone": "UTC" });
    t.send("POST", "/api/blocks", &[], Some(json!({ "title": "Chores", "time": time, "contextIds": ["home"] }))).await;
    let lanes = json!({ "calendarId": "me@example.com", "title": "Work", "contextIds": ["home"] });
    t.send("PUT", "/api/events/lanes", &[], Some(lanes)).await;

    *fake.hangs.lock().unwrap() = true;
    let started = std::time::Instant::now();
    assert_eq!(t.get("/api/focus").await.json()["contextIds"], json!(["home"]));
    assert!(started.elapsed().as_secs() < 5);
}

#[tokio::test]
async fn a_token_that_ended_early_is_replaced() {
    let (t, fake) = start(&["me@example.com"]).await;
    *fake.first_token_ended.lock().unwrap() = true;
    let data = t.get(WEEK).await.json();
    assert_eq!((data["events"].as_array().unwrap().len(), &data["problems"]), (2, &json!([])));
}

#[tokio::test]
async fn several_calendars_wait_for_google_only_once() {
    let (t, fake) = start(&["a", "b", "c"]).await;
    *fake.hangs.lock().unwrap() = true;
    let start = std::time::Instant::now();
    for _ in 0..2 {
        let data = t.get(WEEK).await.json();
        assert_eq!(data["problems"].as_array().unwrap().len(), 3);
        assert!(data["problems"][2].as_str().unwrap().contains("can't be reached"), "{data}");
    }
    assert!(start.elapsed().as_secs() < 14);
}

#[tokio::test]
async fn other_websites_cannot_read_events() {
    let (t, _) = start(&["me@example.com"]).await;
    for (origin, allowed) in [("https://example.com", false), ("http://localhost:3000", true)] {
        let r = t.send("GET", WEEK, &[("origin", origin)], None).await;
        assert_eq!(r.headers.contains_key("access-control-allow-origin"), allowed, "{origin}");
        let r = t.send("GET", "/api/focus", &[("origin", origin)], None).await;
        assert_eq!(r.headers.contains_key("access-control-allow-origin"), allowed, "{origin}");
    }
}

#[tokio::test]
async fn what_was_read_last_stands_in_for_a_calendar_that_fails() {
    use tohdohboard_server::blocks::Span;
    use tohdohboard_server::{Config, calendar::Calendar};

    let (_t, fake) = start(&["me@example.com", "other@example.com"]).await;
    let config = Config::from_toml(&fake.config.lock().unwrap()).unwrap();
    let calendar = Calendar::new(config.google.as_ref());
    let day = |start: &str, end: &str| Span { start: start.parse().unwrap(), end: end.parse().unwrap() };
    assert_eq!(calendar.events_soon(day("2026-01-05T00:00:00Z", "2026-01-06T00:00:00Z")).await.len(), 2);
    // Another day, of which nothing is known yet.
    *fake.failure.lock().unwrap() = Some((503, "backendError"));
    assert_eq!(calendar.events_soon(day("2026-01-06T00:00:00Z", "2026-01-07T00:00:00Z")).await.len(), 2);
}
