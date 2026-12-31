//! Loading and saving the board, and its archive, on the server.
//!
//! The server is found through `TOHDOH_URL`, the full URL of its `/api/data`
//! endpoint. The archive endpoints are derived from it by replacing the
//! trailing `/data` (see [`sibling_url`]). Nothing is stored on this machine,
//! and no timeout is configured.
//!
//! Every command loads the whole document and, if it changed anything, saves
//! the whole document back. The server refuses the save if the board has
//! changed since it was loaded ([`BoardChanged`]). Servers that don't send
//! versions have no such check: there the last writer wins.

use anyhow::{Context as AnyhowContext, Result, bail};
use reqwest::{Method, StatusCode};
use reqwest::header::{ETAG, IF_MATCH};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::env;
use tohdohboard_types::{
    ArchiveData, ArchivedCount, ArchivedTask, BlocksData, PlanningData, RestoredCount, TaskIds, TimeBlock, TohdohBoardData, WorkSession, WorkedData,
};

/// The save was refused because the board has changed since it was loaded.
/// Nothing was written.
#[derive(Debug, thiserror::Error)]
#[error("The board was changed elsewhere in the meantime, so nothing was saved. Please try again.")]
pub struct BoardChanged;

/// Handle to the server that stores the board.
#[derive(Clone)]
pub struct Storage {
    /// Value of `TOHDOH_URL`: the server's `/api/data` URL.
    url: String,
}

/// Derives another API endpoint from the `/api/data` URL by replacing its
/// trailing `/data` with `/<name>`: `http://h:3001/api/data` + `archive`
/// gives `http://h:3001/api/archive`. A trailing slash is tolerated.
///
/// # Errors
///
/// Fails if the URL does not end in `/data`.
pub fn sibling_url(data_url: &str, name: &str) -> Result<String> {
    match data_url.trim_end_matches('/').strip_suffix("/data") {
        Some(base) => Ok(format!("{base}/{name}")),
        None => bail!("TOHDOH_URL must end in /data (got '{data_url}'), cannot derive the /{name} endpoint."),
    }
}

impl Storage {
    /// Finds the server from the environment, without contacting it.
    ///
    /// # Errors
    ///
    /// Fails if `TOHDOH_URL` is unset or empty.
    pub fn new() -> Result<Self> {
        match env::var("TOHDOH_URL") {
            Ok(url) if !url.trim().is_empty() => Ok(Self::remote(url)),
            _ => bail!(
                "TOHDOH_URL is not set. Point it at your TohdohBoard server, for example:\n  \
                 export TOHDOH_URL=\"http://localhost:3001/api/data\""
            ),
        }
    }

    /// Storage for the server's `/api/data` URL.
    pub(crate) fn remote(url: String) -> Self {
        Self { url }
    }

    /// Reads the whole board document, and its version (the `ETag`) if the server
    /// sends one. Pass the version to [`Storage::save`].
    ///
    /// # Errors
    ///
    /// Fails on network errors, a non-success HTTP status or unparseable JSON.
    pub fn load(&self) -> Result<(TohdohBoardData, Option<String>)> {
        let resp = get(&self.url, "board")?;
        let version = resp.headers().get(ETAG).and_then(|v| v.to_str().ok()).map(str::to_owned);
        Ok((parse_json(resp, "board")?, version))
    }

    /// Writes the whole board document, on the condition that the board on the
    /// server is still at `version`, the one `data` was loaded with.
    ///
    /// # Errors
    ///
    /// Fails with [`BoardChanged`] if the board has changed since it was loaded.
    /// Also fails on network errors or any other non-success HTTP status.
    pub fn save(&self, data: &TohdohBoardData, version: Option<&str>) -> Result<()> {
        let mut request = reqwest::blocking::Client::new().put(&self.url).json(data);
        if let Some(version) = version {
            request = request.header(IF_MATCH, version);
        }
        let resp = request.send().context("Failed to save data to remote server")?;
        if resp.status() == StatusCode::PRECONDITION_FAILED {
            return Err(BoardChanged.into());
        }
        check_status(&resp)
    }

    /// Lists archived tasks, newest archived first (`GET /api/archive`).
    ///
    /// # Errors
    ///
    /// Same failure modes as [`Storage::load`].
    pub fn archive_list(&self) -> Result<Vec<ArchivedTask>> {
        let archive: ArchiveData = parse_json(get(&sibling_url(&self.url, "archive")?, "archive")?, "archive")?;
        Ok(archive.tasks)
    }

    /// Moves the tasks with these ids from the board to the archive
    /// (`POST /api/archive`) and returns how many were moved; unknown ids are
    /// ignored.
    ///
    /// # Errors
    ///
    /// Same failure modes as [`Storage::load`].
    pub fn archive_tasks(&self, ids: &[String]) -> Result<usize> {
        let reply: ArchivedCount = post_ids(&sibling_url(&self.url, "archive")?, ids)?;
        Ok(reply.archived)
    }

    /// Moves the archived tasks with these ids back to the board
    /// (`POST /api/archive/restore`) and returns how many were restored;
    /// unknown ids are ignored.
    ///
    /// # Errors
    ///
    /// Same failure modes as [`Storage::load`].
    pub fn archive_restore(&self, ids: &[String]) -> Result<usize> {
        let reply: RestoredCount = post_ids(&sibling_url(&self.url, "archive/restore")?, ids)?;
        Ok(reply.restored)
    }

    /// Loads goals, sprints and their settings (`GET /api/planning`).
    ///
    /// # Errors
    ///
    /// Same failure modes as [`Storage::load`].
    pub fn planning(&self) -> Result<PlanningData> {
        parse_json(get(&sibling_url(&self.url, "planning")?, "goals and sprints")?, "planning")
    }

    /// Loads the time blocks of a period (`GET /api/blocks`). `start` and `end`
    /// are RFC 3339 times.
    ///
    /// # Errors
    ///
    /// Same failure modes as [`Storage::load`].
    pub fn blocks(&self, start: &str, end: &str) -> Result<Vec<TimeBlock>> {
        let blocks: BlocksData = self.in_period("blocks", "time blocks", start, end)?;
        Ok(blocks.blocks)
    }

    /// Loads when tasks were worked on in a period (`GET /api/worked`).
    ///
    /// # Errors
    ///
    /// Same failure modes as [`Storage::load`].
    pub fn worked(&self, start: &str, end: &str) -> Result<Vec<WorkSession>> {
        let worked: WorkedData = self.in_period("worked", "worked time", start, end)?;
        Ok(worked.sessions)
    }

    fn in_period<T: DeserializeOwned>(&self, name: &str, what: &str, start: &str, end: &str) -> Result<T> {
        // In a URL, a plain `+` means a space.
        let query = format!("{name}?start={start}&end={end}").replace('+', "%2B");
        parse_json(get(&sibling_url(&self.url, &query)?, what)?, what)
    }

    /// Sends a change to a goal, a sprint or the settings, and returns the new
    /// state of it all. `path` is the part of the URL after `/api/`.
    ///
    /// # Errors
    ///
    /// Fails with the server's message if the change breaks a rule. Otherwise
    /// the same failure modes as [`Storage::load`].
    pub fn change_planning(&self, method: Method, path: &str, body: &impl Serialize) -> Result<PlanningData> {
        let resp = reqwest::blocking::Client::new()
            .request(method, sibling_url(&self.url, path)?)
            .json(body)
            .send()
            .context("Failed to reach remote server")?;
        if matches!(resp.status(), StatusCode::NOT_FOUND | StatusCode::UNPROCESSABLE_ENTITY) {
            let status = resp.status();
            let message = resp.text()?;
            // Servers without goals and sprints send no text.
            match message.trim() {
                "" => bail!("Remote server returned error: {status}"),
                message => bail!("{message}"),
            }
        }
        check_status(&resp)?;
        parse_json(resp, "planning")
    }
}

/// Fails with the HTTP status if `resp` is not a success.
fn check_status(resp: &reqwest::blocking::Response) -> Result<()> {
    if !resp.status().is_success() {
        bail!("Remote server returned error: {}", resp.status());
    }
    Ok(())
}

/// Blocking `GET` of `url`. `what` names the document in errors.
fn get(url: &str, what: &str) -> Result<reqwest::blocking::Response> {
    let resp = reqwest::blocking::get(url)
        .with_context(|| format!("Failed to fetch {what} from remote server"))?;
    check_status(&resp)?;
    Ok(resp)
}

/// Parses a response body as JSON. `what` names the document in errors.
fn parse_json<T: DeserializeOwned>(resp: reqwest::blocking::Response, what: &str) -> Result<T> {
    resp.json()
        .with_context(|| format!("Failed to parse {what} JSON from remote server"))
}

/// Blocking `POST` of these task ids to `url`; returns the parsed reply.
fn post_ids<T: DeserializeOwned>(url: &str, ids: &[String]) -> Result<T> {
    let resp = reqwest::blocking::Client::new()
        .post(url)
        .json(&TaskIds { task_ids: ids.to_vec() })
        .send()
        .context("Failed to reach remote server")?;
    check_status(&resp)?;
    parse_json(resp, "reply")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{self, reply};

    const BOARD: &str = r#"{ "tasks": [], "contexts": [], "columns": [] }"#;

    #[test]
    fn sibling_url_replaces_trailing_data() {
        assert_eq!(sibling_url("http://h:3001/api/data", "archive").unwrap(), "http://h:3001/api/archive");
        assert_eq!(sibling_url("http://h/api/data/", "archive/restore").unwrap(), "http://h/api/archive/restore");
        assert!(sibling_url("http://h/board", "archive").is_err());
    }

    #[test]
    fn save_sends_the_loaded_version_and_reports_a_conflict() {
        let (url, requests) = test_server::start(vec![
            reply("200 OK", "ETag: \"v1\"\r\n", BOARD),
            reply("412 Precondition Failed", "", ""),
        ]);
        let st = Storage::remote(url);
        let (data, version) = st.load().unwrap();
        assert!(st.save(&data, version.as_deref()).unwrap_err().is::<BoardChanged>());

        let save = requests.iter().nth(1).unwrap();
        assert!(save.starts_with("PUT /api/data"), "{save}");
        assert!(save.to_lowercase().contains("\r\nif-match: \"v1\"\r\n"), "{save}");
        assert!(!save.contains("etag"), "the version must not end up in the document: {save}");
    }

    #[test]
    fn without_a_version_the_save_is_unconditional() {
        let (url, requests) = test_server::start(vec![reply("200 OK", "", BOARD), reply("200 OK", "", "")]);
        let st = Storage::remote(url);
        let (data, version) = st.load().unwrap();
        assert_eq!(version, None);
        st.save(&data, version.as_deref()).unwrap();
        let save = requests.iter().nth(1).unwrap();
        assert!(!save.to_lowercase().contains("if-match"), "{save}");
    }

    #[test]
    fn archive_requests_go_to_the_archive_endpoints() {
        let task = r#"{ "tasks": [{ "id": "a", "title": "A", "status": "done", "contextId": "work",
            "createdAt": "", "updatedAt": "", "archivedAt": "2026-01-02T00:00:00Z" }] }"#;
        let (url, requests) = test_server::start(vec![
            reply("200 OK", "", r#"{ "archived": 1 }"#),
            reply("200 OK", "", task),
            reply("200 OK", "", r#"{ "restored": 1 }"#),
        ]);
        let st = Storage::remote(url);
        assert_eq!(st.archive_tasks(&["a".into()]).unwrap(), 1);
        assert_eq!(st.archive_list().unwrap()[0].task.id, "a");
        assert_eq!(st.archive_restore(&["a".into()]).unwrap(), 1);

        let requests: Vec<_> = requests.iter().collect();
        assert!(requests[0].starts_with("POST /api/archive "), "{}", requests[0]);
        assert!(requests[0].contains(r#"{"taskIds":["a"]}"#), "{}", requests[0]);
        assert!(requests[1].starts_with("GET /api/archive "), "{}", requests[1]);
        assert!(requests[2].starts_with("POST /api/archive/restore "), "{}", requests[2]);
    }

    #[test]
    fn the_offset_of_a_period_is_escaped() {
        let (url, requests) = test_server::start(vec![reply("200 OK", "", r#"{ "blocks": [] }"#)]);
        let blocks = Storage::remote(url).blocks("2026-01-05T00:00:00+01:00", "2026-01-06T00:00:00+01:00").unwrap();
        assert!(blocks.is_empty());
        let request = requests.iter().next().unwrap();
        assert!(request.starts_with("GET /api/blocks?start=2026-01-05T00:00:00%2B01:00&end=2026-01-06T00:00:00%2B01:00 "), "{request}");
    }

    #[test]
    fn a_refused_planning_change_shows_the_servers_message() {
        let (url, requests) = test_server::start(vec![
            reply("422 Unprocessable Entity", "", "The title is missing.\n"),
            reply("404 Not Found", "", ""),
        ]);
        let st = Storage::remote(url);
        let err = st.change_planning(Method::PATCH, "goals/a", &()).unwrap_err();
        assert_eq!(err.to_string(), "The title is missing.");
        let err = st.change_planning(Method::PATCH, "goals/a", &()).unwrap_err();
        assert!(err.to_string().contains("404"), "{err}");
        assert!(requests.iter().next().unwrap().starts_with("PATCH /api/goals/a "));
    }
}
