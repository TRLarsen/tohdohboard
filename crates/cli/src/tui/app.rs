//! The state of the app, and what the keys do.

use crate::tui::board::cell;
use crate::tui::change::{Change, Refusal};
use crate::tui::day::{self, Row};
use crate::tui::form::{Form, Outcome};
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
    /// What is shown: the state of the server with the changes that are on their
    /// way. Unset until loaded.
    pub latest: Option<Snapshot>,
    /// The last known state of the server.
    confirmed: Option<Snapshot>,
    pub view: View,
    pub cursor: Cursor,
    /// Ids of the folded swimlanes.
    pub folded: HashSet<String>,
    /// The day that the day view shows.
    pub day: NaiveDate,
    /// The selected line of the day view.
    pub day_row: usize,
    pub help: bool,
    pub form: Option<Form>,
    /// A change that the user has to confirm.
    pub question: Option<Change>,
    /// What went wrong, until the user has seen it.
    pub error: Option<String>,
    /// Whether the last attempt to load failed.
    pub is_offline: bool,
    now: DateTime<Local>,
    /// How many changes the server hasn't answered yet.
    pending: usize,
    /// Whether the user wants to quit once everything is saved.
    is_quitting: bool,
    is_over: bool,
    requests: Sender<Request>,
}

impl App {
    /// An app that hasn't loaded anything yet.
    pub fn new(requests: Sender<Request>, now: DateTime<Local>) -> Self {
        Self {
            latest: None,
            confirmed: None,
            view: View::Board,
            cursor: Cursor::default(),
            folded: HashSet::new(),
            day: now.date_naive(),
            day_row: 0,
            help: false,
            form: None,
            question: None,
            error: None,
            is_offline: false,
            now,
            pending: 0,
            is_quitting: false,
            is_over: false,
            requests,
        }
    }

    /// Whether the user has quit.
    pub fn is_over(&self) -> bool {
        self.is_over || (self.is_quitting && self.pending == 0)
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

    /// Whether the app is only open until everything is saved.
    pub fn is_quitting(&self) -> bool {
        self.is_quitting
    }

    /// Whether changes are on their way to the server.
    pub fn is_saving(&self) -> bool {
        self.pending > 0
    }

    /// Takes over what the server has.
    pub fn on_reply(&mut self, reply: Reply) {
        if let Some((change, result)) = reply.changed {
            self.pending -= 1;
            if let (Ok(()), Some(confirmed)) = (&result, &mut self.confirmed) {
                // In case loading failed. If this fails too, it is out of date anyway.
                let _ = change.preview(confirmed);
            }
            self.on_changed(&change, result);
        }
        self.is_offline = reply.latest.is_err();
        match reply.latest {
            Ok(latest) => self.confirmed = Some(latest),
            Err(error) if self.confirmed.is_none() => self.error = Some(format!("{error:#}")),
            Err(_) => {}
        }
        // Until the last answer, it doesn't have the changes that are on their way.
        if self.pending == 0 && self.confirmed.is_some() {
            let selected = self.day_key();
            self.latest.clone_from(&self.confirmed);
            self.place_cursor();
            self.select_day_key(selected);
        }
    }

    fn on_changed(&mut self, change: &Change, result: anyhow::Result<()>) {
        let is_from_form = matches!(change, Change::Save { .. });
        match (result, &mut self.form) {
            (Ok(()), _) if is_from_form => {
                self.form = None;
                self.cursor.task = Some(change.task_id().to_owned());
            }
            (Ok(()), _) => {}
            (Err(error), Some(form)) if is_from_form => {
                if let Some(Refusal::Clash { latest, .. }) = error.downcast_ref() {
                    form.update(latest);
                }
                form.on_error(format!("{error:#}"));
                self.is_quitting = false;
            }
            (Err(error), _) => {
                self.error = Some(format!("Your last change wasn't saved. {error:#}"));
                self.is_quitting = false;
            }
        }
    }

    /// Shows a change and sends it to the server.
    fn change(&mut self, change: Change) {
        let Some(latest) = &mut self.latest else { return };
        // The form stays open until it is saved.
        if !matches!(change, Change::Save { .. })
            && let Err(refusal) = change.preview(latest)
        {
            self.error = Some(refusal.to_string());
            return;
        }
        self.place_cursor();
        if self.requests.send(Request::Change(change, self.day)).is_ok() {
            self.pending += 1;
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

    /// The task that keys are for.
    fn target(&self) -> Option<&Task> {
        match self.view {
            View::Board => self.cursor_task(),
            View::Day => self.day_rows()?.get(self.day_row)?.task,
        }
    }

    /// What tells the selected line of the day view from others.
    fn day_key(&self) -> Option<(Option<String>, String)> {
        let rows = self.day_rows()?;
        rows.get(self.day_row).map(|row| (row.task.map(|t| t.id.clone()), row.title.to_owned()))
    }

    fn select_day_key(&mut self, key: Option<(Option<String>, String)>) {
        let is_same = |row: &Row, (id, title): &(Option<String>, String)| match (row.task, id) {
            (Some(task), Some(id)) => task.id == *id,
            (None, None) => row.title == *title,
            _ => false,
        };
        let Some(rows) = self.day_rows() else { return };
        let found = key.and_then(|key| rows.iter().position(|row| is_same(row, &key)));
        self.day_row = found.unwrap_or_else(|| self.day_row.min(rows.len().saturating_sub(1)));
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
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.is_over = true;
            return;
        }
        // Whoever goes on working doesn't want to quit any more.
        self.is_quitting = false;
        if let Some(form) = &mut self.form {
            match form.on_key(key) {
                Outcome::Stay => {}
                Outcome::Close => self.form = None,
                Outcome::Save(change) => self.change(change),
            }
            return;
        }
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return;
        }
        if self.help {
            self.help = false;
            return;
        }
        if let Some(change) = self.question.take() {
            if key.code == KeyCode::Char('y') {
                self.change(change);
            }
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.is_quitting = true,
            KeyCode::Char('e') | KeyCode::Enter => {
                if let (Some(latest), Some(task)) = (&self.latest, self.target()) {
                    self.form = Some(Form::edit(latest, task));
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                self.question = self.target().map(|task| Change::Delete { task_id: task.id.clone() });
            }
            KeyCode::Char('x') => {
                self.question = self.target().map(|task| Change::Archive { task_id: task.id.clone() });
            }
            KeyCode::Char('s') => self.toggle_sprint(),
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

    /// Inserts pasted text into the form, if one is open.
    pub fn on_paste(&mut self, text: &str) {
        if let Some(form) = &mut self.form {
            form.on_paste(text);
        }
    }

    fn toggle_sprint(&mut self) {
        let Some(task_id) = self.target().map(|task| task.id.clone()) else { return };
        match self.latest.as_ref().and_then(|latest| latest.planning.sprint.as_ref()) {
            Some(open) => {
                let is_in = !self.in_sprint(&task_id);
                self.change(Change::Sprint { sprint_id: open.sprint.id.clone(), task_id, is_in });
            }
            None => self.error = Some("There is no sprint. Start one with `tohdoh sprint start`, or in the web app.".into()),
        }
    }

    /// Moves the selected task to the next column or swimlane in a direction.
    fn move_task(&mut self, columns: isize, lanes: isize) {
        let (Some(task), Some(board)) = (self.cursor_task(), self.board()) else { return };
        let next = |ids: Vec<&String>, current: &str, by| if by == 0 { None } else { neighbour(ids.into_iter(), current, by) };
        let column = next(board.columns.iter().map(|c| &c.id).collect(), &task.status, columns);
        let lane = next(board.contexts.iter().map(|c| &c.id).collect(), &task.context_id, lanes);
        if column.is_some() || lane.is_some() {
            self.change(Change::Move { task_id: task.id.clone(), column, lane });
        }
    }

    fn on_board_key(&mut self, key: KeyEvent) {
        let has_shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('H') => self.move_task(-1, 0),
            KeyCode::Char('L') => self.move_task(1, 0),
            KeyCode::Char('K') => self.move_task(0, -1),
            KeyCode::Char('J') => self.move_task(0, 1),
            KeyCode::Left if has_shift => self.move_task(-1, 0),
            KeyCode::Right if has_shift => self.move_task(1, 0),
            KeyCode::Up if has_shift => self.move_task(0, -1),
            KeyCode::Down if has_shift => self.move_task(0, 1),
            KeyCode::Char('a') => {
                if let Some(latest) = &self.latest {
                    self.form = Some(Form::add(latest, &self.cursor.lane, &self.cursor.column));
                }
            }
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
