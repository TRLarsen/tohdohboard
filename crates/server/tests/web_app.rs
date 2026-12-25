//! Serving the built web app next to the API.

mod common;

use axum::http::StatusCode;
use common::TestApp;

/// An app serving a minimal web build. Keep the `TempDir` alive while using it.
fn app_with_web() -> (tempfile::TempDir, TestApp) {
    let web = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(web.path().join("_next/static")).unwrap();
    std::fs::write(web.path().join("index.html"), "<p>board</p>").unwrap();
    std::fs::write(web.path().join("404.html"), "<p>missing</p>").unwrap();
    std::fs::write(web.path().join("_next/static/app.js"), "1").unwrap();
    let app = TestApp::new(&format!("web_dir = {:?}", web.path().to_str().unwrap()));
    (web, app)
}

#[tokio::test]
async fn serves_the_page_and_the_api() {
    let (_web, t) = app_with_web();
    let r = t.get("/").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.headers["content-type"], "text/html");
    assert_eq!(r.text, "<p>board</p>");
    assert_eq!(t.get("/api/data").await.json()["columns"][2]["id"], "done");
}

#[tokio::test]
async fn only_versioned_files_are_cached() {
    let (_web, t) = app_with_web();
    assert_eq!(t.get("/").await.headers["cache-control"], "no-cache");
    assert_eq!(t.get("/").await.headers["content-security-policy"], "frame-ancestors 'none'");
    let r = t.get("/_next/static/app.js").await;
    assert!(r.headers["cache-control"].to_str().unwrap().contains("immutable"));
    let r = t.get("/_next/static/gone.js").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.headers["cache-control"], "no-cache");
}

#[tokio::test]
async fn unknown_paths_are_404() {
    let (_web, t) = app_with_web();
    let r = t.get("/nope").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.text, "<p>missing</p>");
    let r = t.get("/api/nope").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.text, "");
}

#[tokio::test]
async fn board_files_are_not_served() {
    let (_web, t) = app_with_web();
    std::fs::write(t.path("data.json"), "{}").unwrap();
    let name = t.dir.path().file_name().unwrap().to_str().unwrap().to_owned();
    for path in [
        "/data.json".to_owned(),
        format!("/../{name}/data.json"),
        format!("/%2e%2e/{name}/data.json"),
    ] {
        assert_eq!(t.get(&path).await.status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn without_web_dir_only_the_api_is_served() {
    let t = TestApp::new("");
    assert_eq!(t.get("/").await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get("/api/data").await.status, StatusCode::OK);
}
