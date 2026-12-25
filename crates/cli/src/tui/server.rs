//! Talking to the server on a thread of its own, so that the app keeps
//! responding while the network is slow.

use crate::storage::Storage;
use crate::tui::day;
use anyhow::Result;
use chrono::NaiveDate;
use std::sync::mpsc::{Receiver, Sender};
use tohdohboard_types::{PlanningData, TimeBlock, TohdohBoardData, WorkSession};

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
}

/// The answer to a [`Request`].
pub struct Reply {
    /// What the server has now, or why it couldn't be loaded.
    pub latest: Result<Snapshot>,
}

/// Does requests until the app is gone.
pub fn work<E: From<Reply>>(storage: &Storage, requests: &Receiver<Request>, events: &Sender<E>) {
    for request in requests {
        let Request::Load(day) = request;
        if events.send(Reply { latest: load(storage, day) }.into()).is_err() {
            return;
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
