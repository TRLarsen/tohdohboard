//! The board: swimlanes below each other, with the columns side by side.

use crate::tui::app::App;
use crate::tui::day::{deadline_of, short_date};
use crate::tui::draw::{fit, width};
use chrono::NaiveDateTime;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use tohdohboard_types::{Task, TohdohBoardData};

/// Columns narrower than this are hard to read, so then fewer are shown.
const MIN_COLUMN: u16 = 24;

/// The tasks in one swimlane and column, in the order of the board.
pub fn cell<'a>(board: &'a TohdohBoardData, lane: &str, column: &str) -> Vec<&'a Task> {
    board.tasks.iter().filter(|t| t.context_id == lane && t.status == column).collect()
}

/// A line of the board.
enum Line<'a> {
    /// The name of a swimlane.
    Lane(&'a str),
    /// The tasks at this place in each column of a swimlane.
    Tasks(&'a str, usize),
}

/// Draws the board, with the cursor in view.
pub fn draw(app: &App, board: &TohdohBoardData, area: Rect, buf: &mut Buffer) {
    if area.height < 2 || board.columns.is_empty() {
        return;
    }
    let cursor = &app.cursor;
    let count = usize::from(area.width / MIN_COLUMN).clamp(1, board.columns.len());
    let selected = board.columns.iter().position(|c| c.id == cursor.column).unwrap_or(0);
    let first = selected.saturating_sub(count / 2).min(board.columns.len() - count);
    let columns = &board.columns[first..first + count];
    let column_width = area.width / count as u16;
    let x = |index: usize| area.x + index as u16 * column_width;

    for (index, column) in columns.iter().enumerate() {
        let total = board.tasks.iter().filter(|t| t.status == column.id).count();
        let hidden = match index {
            0 if first > 0 => "‹ ",
            _ if index + 1 == count && first + count < board.columns.len() => "› ",
            _ => "  ",
        };
        let text = fit(&format!("{hidden}{} {total}", column.name), column_width - 1);
        let style = if column.id == cursor.column { Style::new().bold().underlined() } else { Style::new().bold() };
        buf.set_string(x(index), area.y, text, style);
    }

    let mut lines = Vec::new();
    let mut cursor_line = 0;
    for lane in &board.contexts {
        if lane.id == cursor.lane {
            cursor_line = lines.len();
        }
        lines.push(Line::Lane(&lane.id));
        if app.folded.contains(&lane.id) {
            continue;
        }
        if lane.id == cursor.lane {
            cursor_line += 1 + cursor.row;
        }
        let height = board.columns.iter().map(|c| cell(board, &lane.id, &c.id).len()).max().unwrap_or(0).max(1);
        lines.extend((0..height).map(|row| Line::Tasks(&lane.id, row)));
    }

    let height = usize::from(area.height - 1);
    let top = cursor_line.saturating_sub(height / 2).min(lines.len().saturating_sub(height));
    for (line, y) in lines.iter().skip(top).take(height).zip(area.y + 1..) {
        match *line {
            Line::Lane(id) => draw_lane(app, board, id, Rect { y, height: 1, ..area }, buf),
            Line::Tasks(lane, row) => {
                for (index, column) in columns.iter().enumerate() {
                    let is_cursor = lane == cursor.lane && column.id == cursor.column && row == cursor.row;
                    let place = Rect::new(x(index), y, column_width - 1, 1);
                    match cell(board, lane, &column.id).get(row) {
                        Some(task) => draw_task(app, task, is_cursor, place, buf),
                        None if is_cursor => buf.set_style(place, Modifier::REVERSED),
                        None => {}
                    }
                }
            }
        }
    }
}

fn draw_lane(app: &App, board: &TohdohBoardData, id: &str, area: Rect, buf: &mut Buffer) {
    let name = board.contexts.iter().find(|c| c.id == id).map_or(id, |c| &c.name);
    let is_folded = app.folded.contains(id);
    let sign = if is_folded { '▸' } else { '▾' };
    let count = board.tasks.iter().filter(|t| t.context_id == id).count();
    let mut style = Style::new().fg(Color::Cyan).bold();
    if is_folded && id == app.cursor.lane {
        style = style.reversed();
    }
    let text = fit(&format!("{sign} {name} ({count})"), area.width);
    let used = width(&text);
    buf.set_string(area.x, area.y, text, style);
    if used + 1 < area.width {
        let line = "─".repeat(usize::from(area.width - used - 1));
        buf.set_string(area.x + used + 1, area.y, line, Modifier::DIM);
    }
}

fn draw_task(app: &App, task: &Task, is_cursor: bool, area: Rect, buf: &mut Buffer) {
    let mut style = Style::new();
    if app.is_done(task) {
        style = style.dim();
    } else if app.is_in_progress(task) {
        style = style.fg(Color::Green);
    }
    if is_cursor {
        style = style.reversed();
    }
    buf.set_style(area, style);
    let due = task.due_date.as_deref().map(|date| short_date(date, app.now().date_naive())).unwrap_or_default();
    let room_for_due = if due.is_empty() { 0 } else { width(&due) + 1 };
    let sign = if app.in_sprint(&task.id) { '•' } else { ' ' };
    let title = fit(&format!("{sign} {}", task.title), area.width.saturating_sub(room_for_due));
    buf.set_string(area.x, area.y, title, style);
    if room_for_due > 0 && room_for_due <= area.width {
        let is_late = !app.is_done(task) && is_late(task, app.now().naive_local());
        let style = if is_late { style.fg(Color::Red).bold() } else { style };
        buf.set_string(area.right() + 1 - room_for_due, area.y, due, style);
    }
}

/// Whether the deadline has passed. A finished task counts too.
pub fn is_late(task: &Task, now: NaiveDateTime) -> bool {
    deadline_of(task).is_some_and(|deadline| deadline <= now)
}
