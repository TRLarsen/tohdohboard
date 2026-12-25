//! Talking to the server on a thread of its own, so that the app keeps
//! responding while the network is slow.

use crate::MAX_ATTEMPTS;
use crate::storage::{BoardChanged, Storage};
use crate::tui::change::{Change, Refusal};
use crate::tui::day;
use anyhow::Result;
use chrono::NaiveDate;
use reqwest::Method;
use std::sync::mpsc::{Receiver, Sender};
use tohdohboard_types::{PlanningData, TaskIds, TimeBlock, TohdohBoardData, WorkSession};

/// What the app shows, as it was on the server at one time.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub board: TohdohBoardData,
    pub planning: PlanningData,
    /// The day that `blocks` and `sessions` are for.
    pub day: NaiveDate,
    pub blocks: Vec<TimeBlock>,
    pub sessions: Vec<WorkSession>,
}

/// Something to do on the server. Requests are done in order.
#[derive(Debug)]
pub enum Request {
    /// Load everything, with the time of this day.
    Load(NaiveDate),
    /// Make a change, and then load.
    Change(Change, NaiveDate),
}

/// The answer to a [`Request`].
pub struct Reply {
    /// How the change went, if there was one.
    pub changed: Option<(Change, Result<()>)>,
    /// What the server has now, or why it couldn't be loaded.
    pub latest: Result<Snapshot>,
}

/// Does requests until the app is gone.
pub fn work<E: From<Reply>>(storage: &Storage, requests: &Receiver<Request>, events: &Sender<E>) {
    let mut waiting = None;
    while let Some(request) = waiting.take().or_else(|| requests.recv().ok()) {
        waiting = requests.try_recv().ok();
        // Every request loads, so the one that is waiting does too.
        if waiting.is_some() && matches!(request, Request::Load(_)) {
            continue;
        }
        let (changed, day) = match request {
            Request::Load(day) => (None, day),
            Request::Change(change, day) => {
                let result = make(storage, &change);
                (Some((change, result)), day)
            }
        };
        if events.send(Reply { changed, latest: load(storage, day) }.into()).is_err() {
            return;
        }
    }
}

fn make(storage: &Storage, change: &Change) -> Result<()> {
    match change {
        Change::Archive { task_id } => match storage.archive_tasks(std::slice::from_ref(task_id))? {
            0 => Err(Refusal::Gone.into()),
            _ => Ok(()),
        },
        Change::Sprint { sprint_id, task_id, is_in } => {
            let path = format!("sprints/{sprint_id}/tasks{}", if *is_in { "" } else { "/remove" });
            storage.change_planning(Method::POST, &path, &TaskIds { task_ids: vec![task_id.clone()] })?;
            Ok(())
        }
        Change::Move { .. } | Change::Save { .. } | Change::Delete { .. } => {
            for _ in 0..MAX_ATTEMPTS {
                let (mut board, version) = storage.load()?;
                change.apply(&mut board)?;
                match storage.save(&board, version.as_deref()) {
                    Err(error) if error.is::<BoardChanged>() => {}
                    result => return result,
                }
            }
            Err(BoardChanged.into())
        }
    }
}

fn load(storage: &Storage, day: NaiveDate) -> Result<Snapshot> {
    let (mut board, _) = storage.load()?;
    board.contexts.sort_by(|a, b| by_position(&a.position, &b.position));
    board.columns.sort_by(|a, b| by_position(&a.position, &b.position));
    let [start, end] = [day, day + chrono::Days::new(1)].map(|d| day::midnight(d).to_rfc3339());
    Ok(Snapshot {
        board,
        planning: storage.planning()?,
        day,
        blocks: storage.blocks(&start, &end)?,
        sessions: storage.worked(&start, &end)?,
    })
}

fn by_position(a: &Option<serde_json::Number>, b: &Option<serde_json::Number>) -> std::cmp::Ordering {
    use crate::display::position_of;
    position_of(a).total_cmp(&position_of(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{self, reply};

    #[test]
    fn a_change_is_made_on_the_latest_board() {
        let board = |lane: &str| {
            let board = format!(
                r#"{{ "tasks": [{{ "id": "a", "title": "A", "status": "todo", "contextId": "{lane}", "createdAt": "", "updatedAt": "" }}],
                "contexts": [], "columns": [{{ "id": "done", "name": "Done" }}], "note": "keep" }}"#
            );
            reply("200 OK", &format!("ETag: \"{lane}\"\r\n"), &board)
        };
        let (url, requests) =
            test_server::start(vec![board("old"), reply("412 Precondition Failed", "", ""), board("new"), reply("200 OK", "", "")]);
        let change = Change::Move { task_id: "a".into(), column: Some("done".into()), lane: None };
        make(&Storage::remote(url), &change).unwrap();
        let save = requests.iter().nth(3).unwrap();
        assert!(save.to_lowercase().contains("if-match: \"new\""), "{save}");
        for part in [r#""status":"done""#, r#""contextId":"new""#, r#""note":"keep""#] {
            assert!(save.contains(part), "{save}");
        }
    }

    #[test]
    fn only_the_last_of_several_loads_is_done() {
        let days: [NaiveDate; 2] = ["2026-01-01", "2026-01-02"].map(|day| day.parse().unwrap());
        let (requests, inbox) = std::sync::mpsc::channel();
        for day in days {
            requests.send(Request::Load(day)).unwrap();
        }
        drop(requests);
        let planning = r#"{ "settings": {}, "goals": [], "pastSprints": [], "overGoalCap": false }"#;
        let (url, _requests) = test_server::start(
            [r#"{ "tasks": [], "contexts": [], "columns": [] }"#, planning, r#"{ "blocks": [] }"#, r#"{ "sessions": [] }"#]
                .map(|body| reply("200 OK", "", body))
                .into(),
        );
        let (events, replies) = std::sync::mpsc::channel::<Reply>();
        work(&Storage::remote(url), &inbox, &events);
        drop(events);
        let loaded: Vec<_> = replies.iter().map(|reply| reply.latest.unwrap().day).collect();
        assert_eq!(loaded, [days[1]]);
    }

    #[test]
    fn a_task_that_was_archived_elsewhere_is_an_error() {
        let (url, _requests) = test_server::start(vec![reply("200 OK", "", r#"{ "archived": 0 }"#)]);
        let error = make(&Storage::remote(url), &Change::Archive { task_id: "a".into() }).unwrap_err();
        assert!(error.is::<Refusal>());
    }
}
