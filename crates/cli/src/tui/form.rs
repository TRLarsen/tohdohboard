//! The form for a task.

use crate::display::now;
use crate::goals::in_tree_order;
use crate::tui::change::Change;
use crate::tui::draw::{fit, popup};
use crate::tui::server::Snapshot;
use crate::with_time;
use chrono::{Datelike, NaiveDate, NaiveTime};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};
use ratatui_textarea::{CursorMove, TextArea, WrapMode};
use tohdohboard_types::Task;
use uuid::Uuid;

/// A field with text.
struct Text {
    area: TextArea<'static>,
    /// The text as it is on the board.
    stored: String,
    has_lines: bool,
}

impl Text {
    fn new(stored: &str, has_lines: bool) -> Self {
        let mut text = Self { area: TextArea::default(), stored: String::new(), has_lines };
        text.set(stored);
        text
    }

    fn set(&mut self, stored: &str) {
        // Not inserted, because then it could be undone.
        self.area = TextArea::new(self.clean(stored).split('\n').map(str::to_owned).collect());
        self.area.set_cursor_line_style(Style::new());
        if self.has_lines {
            self.area.set_wrap_mode(WrapMode::WordOrGlyph);
        } else {
            self.area.move_cursor(CursorMove::End);
        }
        self.stored = self.text();
    }

    fn insert(&mut self, text: &str) {
        self.area.insert_str(self.clean(text));
    }

    /// `text` with only the line breaks that this field can have.
    fn clean(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.has_lines { text } else { text.replace('\n', " ") }
    }

    fn on_key(&mut self, key: KeyEvent) {
        let is_control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            // As in a shell. The widget would undo, and delete the line for Ctrl-J,
            // which is what some terminals send for Ctrl-Enter.
            KeyCode::Char('u') if is_control => {
                self.area.delete_line_by_head();
            }
            KeyCode::Char('z') if is_control => {
                self.area.undo();
            }
            KeyCode::Char('j') if is_control => self.area.insert_newline(),
            _ => {
                self.area.input(key);
            }
        }
    }

    fn text(&self) -> String {
        self.area.lines().join("\n")
    }

    fn is_changed(&self) -> bool {
        self.text() != self.stored
    }

    /// Takes over a new stored text, unless the user has changed this one.
    fn update(&mut self, stored: &str) {
        let changed = self.is_changed().then(|| self.area.clone());
        self.set(stored);
        if let Some(area) = changed {
            self.area = area;
        }
    }
}

/// A field with one of several values.
struct Choice {
    /// Ids and names.
    options: Vec<(String, String)>,
    selected: String,
    stored: String,
}

impl Choice {
    fn new(mut options: Vec<(String, String)>, stored: &str) -> Self {
        if !options.iter().any(|(id, _)| id == stored) {
            options.push((stored.to_owned(), format!("{stored} (unknown)")));
        }
        Self { options, selected: stored.to_owned(), stored: stored.to_owned() }
    }

    fn step(&mut self, by: isize) {
        let index = self.options.iter().position(|(id, _)| *id == self.selected).unwrap_or(0);
        let count = self.options.len() as isize;
        self.selected.clone_from(&self.options[(index as isize + by).rem_euclid(count) as usize].0);
    }

    fn name(&self) -> &str {
        self.options.iter().find(|(id, _)| *id == self.selected).map_or("", |(_, name)| name.trim_start())
    }

    fn is_changed(&self) -> bool {
        self.selected != self.stored
    }

    fn update(&mut self, stored: &str) {
        let selected = self.is_changed().then(|| self.selected.clone());
        *self = Self::new(std::mem::take(&mut self.options), stored);
        if let Some(selected) = selected {
            self.selected = selected;
        }
    }
}

enum Field {
    Text(Box<Text>),
    Choice(Choice),
}

const NAMES: [&str; 7] = ["Title", "Description", "Swimlane", "Column", "Start", "Due", "Goal"];

/// What a key in the form leads to.
pub enum Outcome {
    /// Go on.
    Stay,
    /// Close the form without saving.
    Close,
    /// Save this. The form stays open until that is done.
    Save(Change),
}

/// The form for a new task, or for one on the board.
pub struct Form {
    /// The task as it was on the board; unset for a new one.
    opened: Option<Box<Task>>,
    /// The task with everything that can't be edited here.
    base: Task,
    /// In the order of [`NAMES`].
    fields: Vec<Field>,
    focus: usize,
    /// Whether it is being saved. Keys do nothing then.
    is_saving: bool,
    message: Option<String>,
    /// Whether the user was asked if the changes can be thrown away.
    is_closing: bool,
}

impl Form {
    /// The form for a new task in this swimlane and column.
    pub fn add(latest: &Snapshot, lane: &str, column: &str) -> Self {
        let task = Task {
            id: Uuid::new_v4().to_string(),
            title: String::new(),
            description: String::new(),
            status: column.to_owned(),
            context_id: lane.to_owned(),
            created_at: now(),
            updated_at: now(),
            due_date: None,
            due_time: None,
            start_date: None,
            start_time: None,
            goal_id: None,
            extra: Default::default(),
        };
        Self::new(latest, task, None)
    }

    /// The form for a task on the board.
    pub fn edit(latest: &Snapshot, task: &Task) -> Self {
        Self::new(latest, task.clone(), Some(Box::new(task.clone())))
    }

    fn new(latest: &Snapshot, base: Task, opened: Option<Box<Task>>) -> Self {
        let lanes = latest.board.contexts.iter().map(|c| (c.id.clone(), c.name.clone())).collect();
        let columns = latest.board.columns.iter().map(|c| (c.id.clone(), c.name.clone())).collect();
        let open_goals = in_tree_order(&latest.planning.goals, false).into_iter().map(|(g, _)| g);
        let current = latest.planning.goals.iter().filter(|g| Some(&g.goal.id) == base.goal_id.as_ref());
        let mut goals = vec![(String::new(), "None".to_owned())];
        for goal in open_goals.chain(current) {
            if !goals.iter().any(|(id, _)| *id == goal.goal.id) {
                goals.push((goal.goal.id.clone(), goal.goal.title.clone()));
            }
        }
        let [title, description, lane, column, start, due, goal] = values(&base);
        let fields = vec![
            Field::Text(Text::new(&title, false).into()),
            Field::Text(Text::new(&description, true).into()),
            Field::Choice(Choice::new(lanes, &lane)),
            Field::Choice(Choice::new(columns, &column)),
            Field::Text(Text::new(&start, false).into()),
            Field::Text(Text::new(&due, false).into()),
            Field::Choice(Choice::new(goals, &goal)),
        ];
        let mut form = Self { opened, base, fields, focus: 0, is_saving: false, message: None, is_closing: false };
        form.show_focus();
        form
    }

    /// Does what a key means.
    pub fn on_key(&mut self, key: KeyEvent) -> Outcome {
        if self.is_saving {
            return Outcome::Stay;
        }
        let was_closing = std::mem::take(&mut self.is_closing);
        self.message = None;
        let has_lines = matches!(&self.fields[self.focus], Field::Text(text) if text.has_lines);
        match (key.code, &mut self.fields[self.focus]) {
            (KeyCode::Esc, _) => {
                if was_closing || !self.is_changed() {
                    return Outcome::Close;
                }
                self.is_closing = true;
                self.message = Some("Press Esc again to throw away what you changed.".into());
            }
            (KeyCode::Char('s'), _) if key.modifiers.contains(KeyModifiers::CONTROL) => return self.save(),
            (KeyCode::Tab, _) => self.move_focus(1),
            (KeyCode::BackTab, _) => self.move_focus(-1),
            (KeyCode::Down, _) if !has_lines => self.move_focus(1),
            (KeyCode::Up, _) if !has_lines => self.move_focus(-1),
            (KeyCode::Enter, _) if !has_lines => return self.save(),
            (KeyCode::Char('m' | 'j'), _) if key.modifiers.contains(KeyModifiers::CONTROL) && !has_lines => return self.save(),
            (KeyCode::Left | KeyCode::Char('h'), Field::Choice(choice)) => choice.step(-1),
            (KeyCode::Right | KeyCode::Char('l' | ' '), Field::Choice(choice)) => choice.step(1),
            (_, Field::Choice(_)) => {}
            (_, Field::Text(text)) => text.on_key(key),
        }
        Outcome::Stay
    }

    /// Inserts text that was pasted into the terminal.
    pub fn on_paste(&mut self, pasted: &str) {
        if let (false, Field::Text(text)) = (self.is_saving, &mut self.fields[self.focus]) {
            text.insert(pasted);
        }
    }

    /// Tells the user why saving failed. They can try again.
    pub fn on_error(&mut self, message: String) {
        self.is_saving = false;
        self.message = Some(message);
    }

    /// Goes on from the latest version of the task, with what the user changed.
    pub fn update(&mut self, latest: &Task) {
        for (field, value) in self.fields.iter_mut().zip(values(latest)) {
            match field {
                Field::Text(text) => text.update(&value),
                Field::Choice(choice) => choice.update(&value),
            }
        }
        self.base = latest.clone();
        self.opened = Some(Box::new(latest.clone()));
        self.show_focus();
    }

    fn is_changed(&self) -> bool {
        self.fields.iter().any(|field| match field {
            Field::Text(text) => text.is_changed(),
            Field::Choice(choice) => choice.is_changed(),
        })
    }

    fn move_focus(&mut self, by: isize) {
        self.focus = (self.focus as isize + by).rem_euclid(self.fields.len() as isize) as usize;
        self.show_focus();
    }

    /// Shows the text cursor only in the field that has the focus.
    fn show_focus(&mut self) {
        for (index, field) in self.fields.iter_mut().enumerate() {
            if let Field::Text(text) = field {
                text.area.set_cursor_style(if index == self.focus { Style::new().reversed() } else { Style::new() });
            }
        }
    }

    fn save(&mut self) -> Outcome {
        if self.opened.is_some() && !self.is_changed() {
            return Outcome::Close;
        }
        match self.task() {
            Ok(task) => {
                self.is_saving = true;
                Outcome::Save(Change::Save { opened: self.opened.clone(), edited: Box::new(task) })
            }
            Err(message) => {
                self.message = Some(message);
                Outcome::Stay
            }
        }
    }

    /// The task as filled in. Fields that weren't changed stay exactly as stored.
    fn task(&self) -> Result<Task, String> {
        let mut task = self.base.clone();
        for (name, field) in NAMES.into_iter().zip(&self.fields) {
            let value = match field {
                Field::Text(text) if text.is_changed() => text.text(),
                Field::Choice(choice) if choice.is_changed() => choice.selected.clone(),
                _ => continue,
            };
            match name {
                "Title" => task.title = value.trim().to_owned(),
                "Description" => task.description = value,
                "Swimlane" => task.context_id = value,
                "Column" => task.status = value,
                "Start" => (task.start_date, task.start_time) = parse_date(&value)?,
                "Due" => (task.due_date, task.due_time) = parse_date(&value)?,
                _ => task.goal_id = Some(value).filter(|id| !id.is_empty()),
            }
        }
        if task.title.is_empty() {
            return Err("Give it a title.".into());
        }
        Ok(task)
    }

    /// Draws the form over the rest.
    pub fn draw(&self, frame: &mut Frame) {
        let area = popup(frame.area(), 78, 17);
        let title = if self.opened.is_some() { " Task " } else { " New task " };
        let block = Block::bordered().title(title);
        let inner = block.inner(area);
        frame.render_widget(Clear, area);
        frame.render_widget(block, area);
        let rows: [_; 8] = Layout::vertical([1, 5, 1, 1, 1, 1, 1, 3].map(Constraint::Length)).areas(inner);
        for (index, (field, row)) in self.fields.iter().zip(rows).enumerate() {
            let [label, value] = Layout::horizontal([Constraint::Length(13), Constraint::Min(0)]).areas(row);
            let is_focused = index == self.focus;
            let name = Line::from(NAMES[index]);
            frame.render_widget(if is_focused { name.cyan().bold() } else { name.dim() }, label);
            match field {
                Field::Text(text) => frame.render_widget(&text.area, value),
                Field::Choice(choice) => {
                    let name = fit(choice.name(), value.width.saturating_sub(4));
                    let text = if is_focused { Line::from(format!("‹ {name} ›")).bold() } else { Line::from(name) };
                    frame.render_widget(text, value);
                }
            }
        }
        let (message, style) = match &self.message {
            _ if self.is_saving => ("Saving…", Style::new()),
            Some(message) => (message.as_str(), Style::new().fg(Color::Red).bold()),
            None => (
                "Tab next field · Ctrl-S save, or Enter outside the description · Esc cancel\n←→ choose · dates as 2026-01-31 or 2026-01-31 17:00",
                Style::new().dim(),
            ),
        };
        frame.render_widget(Paragraph::new(message).style(style).wrap(Wrap { trim: true }), rows[7]);
    }
}

/// The values of a task in the order of [`NAMES`].
fn values(task: &Task) -> [String; 7] {
    [
        task.title.clone(),
        task.description.clone(),
        task.context_id.clone(),
        task.status.clone(),
        with_time(&task.start_date, &task.start_time).unwrap_or_default(),
        with_time(&task.due_date, &task.due_time).unwrap_or_default(),
        task.goal_id.clone().unwrap_or_default(),
    ]
}

/// A date and a time as they are stored.
type DateAndTime = (Option<String>, Option<String>);

/// Reads a date with or without a time. Nothing means no date.
fn parse_date(text: &str) -> Result<DateAndTime, String> {
    let mut words = text.split_whitespace();
    let Some(date) = words.next() else { return Ok((None, None)) };
    let day = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok().filter(|day| (1000..=9999).contains(&day.year()));
    let time = words.next().map(|time| NaiveTime::parse_from_str(time, "%H:%M"));
    match (day, time, words.next()) {
        (Some(day), None, None) => Ok((Some(day.to_string()), None)),
        (Some(day), Some(Ok(time)), None) => Ok((Some(day.to_string()), Some(time.format("%H:%M").to_string()))),
        _ => Err(format!("“{}” is not a date like 2026-01-31 or 2026-01-31 17:00.", text.trim())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_can_have_a_time() {
        let parsed = |date: &str, time: Option<&str>| Ok((Some(date.to_owned()), time.map(str::to_owned)));
        assert_eq!(parse_date("  "), Ok((None, None)));
        assert_eq!(parse_date("2026-1-5"), parsed("2026-01-05", None));
        assert_eq!(parse_date(" 2026-01-05  9:05 "), parsed("2026-01-05", Some("09:05")));
        for bad in ["tomorrow", "2026-02-30", "2026-01-05 25:00", "2026-01-05 9", "2026-01-05 09:00 x", "20260-01-05", "26-01-05"] {
            assert!(parse_date(bad).is_err(), "{bad}");
        }
    }
}
