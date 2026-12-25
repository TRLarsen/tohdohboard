//! The state of the app, and what the keys do.

use crate::tui::board::cell;
use crate::tui::day::{self, Row};
use crate::tui::server::{Reply, Request, Snapshot};
use chrono::{DateTime, Days, Local, NaiveDate};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashSet;
use std::sync::mpsc::Sender;
use tohdohboard_types::{Task, TohdohBoardData};

/// The column whose tasks are finished, as in the web app: the server's default.
const DONE_COLUMN: &str = "done";

/// What is on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Swimlanes and columns.
    Board,
    /// Planned and worked time of one day.
    Day,
}

/// The selected place on the board.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cursor {
    /// Id of the swimlane.
    pub lane: String,
    /// Id of the column.
    pub column: String,
    /// The place in that column of the swimlane.
    pub row: usize,
    /// The task there. The cursor follows it when it moves.
    pub task: Option<String>,
}

/// The state of the app.
pub struct App {
    /// Unset until loaded.
    pub latest: Option<Snapshot>,
    pub view: View,
    pub cursor: Cursor,
    /// Ids of the folded swimlanes.
    pub folded: HashSet<String>,
    /// The day that the day view shows.
    pub day: NaiveDate,
    /// The selected line of the day view.
    pub day_row: usize,
    pub help: bool,
    /// What went wrong, until the user has seen it.
    pub error: Option<String>,
    /// Whether the last attempt to load failed.
    pub is_offline: bool,
    now: DateTime<Local>,
    is_over: bool,
    requests: Sender<Request>,
}

impl App {
    /// An app that hasn't loaded anything yet.
    pub fn new(requests: Sender<Request>, now: DateTime<Local>) -> Self {
        Self {
            latest: None,
            view: View::Board,
            cursor: Cursor::default(),
            folded: HashSet::new(),
            day: now.date_naive(),
            day_row: 0,
            help: false,
            error: None,
            is_offline: false,
            now,
            is_over: false,
            requests,
        }
    }

    /// Whether the user has quit.
    pub fn is_over(&self) -> bool {
        self.is_over
    }

    pub fn now(&self) -> DateTime<Local> {
        self.now
    }

    /// Updates the time. The day view moves on at midnight if it shows today.
    pub fn set_now(&mut self, now: DateTime<Local>) {
        let shows_today = self.day == self.now.date_naive();
        self.now = now;
        if shows_today {
            self.show_day(now.date_naive());
        }
    }

    /// Asks the server for the latest state.
    pub fn load(&self) {
        // Fails only if the thread for the server is gone. Then there is no reply.
        let _ = self.requests.send(Request::Load(self.day));
    }

    /// Takes over what the server has.
    pub fn on_reply(&mut self, reply: Reply) {
        self.is_offline = reply.latest.is_err();
        match reply.latest {
            Ok(latest) => {
                self.latest = Some(latest);
                self.place_cursor();
            }
            Err(error) if self.latest.is_none() => self.error = Some(format!("{error:#}")),
            Err(_) => {}
        }
    }

    pub fn board(&self) -> Option<&TohdohBoardData> {
        self.latest.as_ref().map(|latest| &latest.board)
    }

    /// The task under the cursor.
    pub fn cursor_task(&self) -> Option<&Task> {
        let id = self.cursor.task.as_ref()?;
        self.board()?.tasks.iter().find(|t| t.id == *id)
    }

    /// The lines of the day view, once that day is loaded.
    pub fn day_rows(&self) -> Option<Vec<Row<'_>>> {
        let latest = self.latest.as_ref().filter(|latest| latest.day == self.day)?;
        Some(day::rows(latest, |task| self.is_done(task)))
    }

    pub fn is_done(&self, task: &Task) -> bool {
        task.status == DONE_COLUMN
    }

    /// Whether the task is in the column in which time counts as worked.
    pub fn is_in_progress(&self, task: &Task) -> bool {
        self.latest.as_ref().is_some_and(|latest| latest.planning.settings.work_column == task.status)
    }

    pub fn in_sprint(&self, task_id: &str) -> bool {
        let sprint = self.latest.as_ref().and_then(|latest| latest.planning.sprint.as_ref());
        sprint.is_some_and(|open| open.sprint.tasks.iter().any(|t| t.task_id == task_id))
    }

    /// How many tasks the board view can't show, because their swimlane or
    /// column doesn't exist.
    pub fn hidden_tasks(&self) -> usize {
        self.board().map_or(0, |board| {
            let is_shown = |t: &&Task| {
                board.contexts.iter().any(|c| c.id == t.context_id) && board.columns.iter().any(|c| c.id == t.status)
            };
            board.tasks.len() - board.tasks.iter().filter(is_shown).count()
        })
    }

    /// Does what a key means.
    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            self.is_over = key.code == KeyCode::Char('c');
            return;
        }
        if self.help {
            self.help = false;
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.is_over = true,
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('r') => self.load(),
            KeyCode::Esc => self.error = None,
            KeyCode::Char('1') => self.view = View::Board,
            KeyCode::Char('2') => self.view = View::Day,
            KeyCode::Tab => self.view = if self.view == View::Board { View::Day } else { View::Board },
            _ if self.view == View::Board => self.on_board_key(key),
            _ => self.on_day_key(key),
        }
    }

    fn on_board_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Left | KeyCode::Char('h') => self.move_sideways(-1),
            KeyCode::Right | KeyCode::Char('l') => self.move_sideways(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_up(),
            KeyCode::Down | KeyCode::Char('j') => self.move_down(),
            KeyCode::Char(' ') => {
                if !self.folded.remove(&self.cursor.lane) {
                    self.folded.insert(self.cursor.lane.clone());
                }
                self.cursor.row = 0;
                self.select_at_cursor();
            }
            _ => {}
        }
    }

    fn on_day_key(&mut self, key: KeyEvent) {
        let last_row = self.day_rows().map_or(0, |rows| rows.len().saturating_sub(1));
        match key.code {
            KeyCode::Left | KeyCode::Char('h') => self.show_day(self.day - Days::new(1)),
            KeyCode::Right | KeyCode::Char('l') => self.show_day(self.day + Days::new(1)),
            KeyCode::Char('t') => self.show_day(self.now.date_naive()),
            KeyCode::Up | KeyCode::Char('k') => self.day_row = self.day_row.min(last_row).saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.day_row = (self.day_row + 1).min(last_row),
            _ => {}
        }
    }

    fn show_day(&mut self, day: NaiveDate) {
        if day != self.day {
            self.day = day;
            self.day_row = 0;
            self.load();
        }
    }

    fn move_sideways(&mut self, by: isize) {
        let Some(board) = self.board() else { return };
        if let Some(column) = neighbour(board.columns.iter().map(|c| &c.id), &self.cursor.column, by) {
            self.cursor.column = column;
            self.select_at_cursor();
        }
    }

    fn move_down(&mut self) {
        if self.cursor.row + 1 < self.cell_len() {
            self.cursor.row += 1;
        } else if let Some(lane) = self.neighbour_lane(1) {
            self.cursor.lane = lane;
            self.cursor.row = 0;
        }
        self.select_at_cursor();
    }

    fn move_up(&mut self) {
        if self.cursor.row > 0 {
            self.cursor.row -= 1;
        } else if let Some(lane) = self.neighbour_lane(-1) {
            self.cursor.lane = lane;
            self.cursor.row = self.cell_len().saturating_sub(1);
        }
        self.select_at_cursor();
    }

    fn neighbour_lane(&self, by: isize) -> Option<String> {
        neighbour(self.board()?.contexts.iter().map(|c| &c.id), &self.cursor.lane, by)
    }

    /// How many tasks the cursor can be on in its swimlane and column.
    fn cell_len(&self) -> usize {
        match self.board() {
            Some(board) if !self.folded.contains(&self.cursor.lane) => cell(board, &self.cursor.lane, &self.cursor.column).len(),
            _ => 0,
        }
    }

    /// Selects the task at the place of the cursor, or the last one before it.
    fn select_at_cursor(&mut self) {
        self.cursor.row = self.cursor.row.min(self.cell_len().saturating_sub(1));
        let Some(latest) = &self.latest else { return };
        let tasks = cell(&latest.board, &self.cursor.lane, &self.cursor.column);
        let is_folded = self.folded.contains(&self.cursor.lane);
        self.cursor.task = tasks.get(self.cursor.row).filter(|_| !is_folded).map(|t| t.id.clone());
    }

    /// Puts the cursor on its task, wherever that is now. If the task is gone,
    /// the cursor stays about where it was.
    fn place_cursor(&mut self) {
        let Some(latest) = &self.latest else { return };
        let board = &latest.board;
        let has_lane = |id: &str| board.contexts.iter().any(|c| c.id == id);
        let has_column = |id: &str| board.columns.iter().any(|c| c.id == id);
        let task = board.tasks.iter().find(|t| Some(&t.id) == self.cursor.task.as_ref());
        if let Some(task) = task.filter(|t| has_lane(&t.context_id) && has_column(&t.status)) {
            self.cursor.lane.clone_from(&task.context_id);
            self.cursor.column.clone_from(&task.status);
            let tasks = cell(board, &task.context_id, &task.status);
            self.cursor.row = tasks.iter().position(|t| t.id == task.id).unwrap_or(0);
            self.folded.remove(&self.cursor.lane);
        }
        if !has_lane(&self.cursor.lane) {
            self.cursor.lane = board.contexts.first().map(|c| c.id.clone()).unwrap_or_default();
        }
        if !has_column(&self.cursor.column) {
            self.cursor.column = board.columns.first().map(|c| c.id.clone()).unwrap_or_default();
        }
        self.select_at_cursor();
    }
}

/// The id next to `current`, if there is one.
fn neighbour<'a>(ids: impl Iterator<Item = &'a String>, current: &str, by: isize) -> Option<String> {
    let ids: Vec<_> = ids.collect();
    let index = ids.iter().position(|id| *id == current)?.checked_add_signed(by)?;
    ids.get(index).map(|id| (*id).clone())
}
