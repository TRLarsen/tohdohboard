//! The frame around the views, and helpers for drawing text.

use crate::tui::app::{App, View};
use crate::tui::change::Change;
use crate::tui::{board, day};
use crate::with_time;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use tohdohboard_types::{Task, TohdohBoardData};

const HELP: &str = "\
Arrows or hjkl   Move around; in the day view, ← and → change the day
Shift+arrows     Move the task to another column or swimlane (or HJKL)
a                Add a task here
e, Enter         Edit the task
s                Put the task into the sprint, or take it out
x                Archive the task
d                Delete the task
Tab, 1, 2        Switch between the board and the day
Space            Fold or unfold the swimlane
t                Go to today
r                Load the latest changes now
q                Quit once everything is saved (Ctrl-C: at once)

On the board, • marks tasks in the sprint, green ones are in progress,
and red dates are late.
In the day view, the upper half of a line is planned time (blue for tasks)
and the lower half is worked time (green, or red after the deadline).
◆ is a deadline and │ is now.";

/// How many columns `text` takes.
pub fn width(text: &str) -> u16 {
    Span::raw(text).width().try_into().unwrap_or(u16::MAX)
}

/// `text` cut to `max` columns, with an ellipsis if something is missing.
pub fn fit(text: &str, max: u16) -> String {
    if width(text) <= max {
        return text.to_owned();
    }
    let mut cut = String::new();
    for c in text.chars() {
        cut.push(c);
        if width(&cut) >= max {
            cut.pop();
            break;
        }
    }
    if max > 0 {
        cut.push('…');
    }
    cut
}

/// Draws the whole screen.
pub fn draw(frame: &mut Frame, app: &App) {
    let details = (frame.area().height / 4).clamp(3, 9);
    let [header, main, details, footer] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(0), Constraint::Length(details), Constraint::Length(1)])
            .areas(frame.area());
    frame.render_widget(header_line(app), header);
    frame.render_widget(footer_line(app), footer);
    let Some(latest) = &app.latest else {
        frame.render_widget("Loading…", main);
        return;
    };
    let text = match app.view {
        View::Board => {
            board::draw(app, &latest.board, main, frame.buffer_mut());
            app.cursor_task().map_or_else(Vec::new, |task| task_lines(app, &latest.board, task))
        }
        View::Day => day::draw(app, latest, main, frame.buffer_mut()),
    };
    let block = Block::new().borders(Borders::TOP).border_style(Style::new().dim());
    frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }).block(block), details);
    if let Some(form) = &app.form {
        form.draw(frame);
    }
    if app.help {
        draw_help(frame);
    }
}

fn header_line(app: &App) -> Line<'static> {
    let tab = |name: &'static str, is_open| {
        let span = Span::raw(name);
        if is_open { span.bold().reversed() } else { span.dim() }
    };
    let mut line = vec![tab(" Board ", app.view == View::Board), " ".into(), tab(" Day ", app.view == View::Day), "  ".into()];
    if app.is_saving() {
        let text = if app.is_quitting() { "Quitting once everything is saved…  " } else { "Saving…  " };
        line.push(text.yellow());
    }
    if app.is_offline {
        line.push("Can't reach the server. This may be out of date.  ".red().bold());
    }
    if let Some(latest) = &app.latest {
        if let Some(open) = &latest.planning.sprint {
            let focus = if open.sprint.focus.is_empty() { "Sprint" } else { &open.sprint.focus };
            line.push(format!("{focus}: {} of {} done, until {}", open.done_count, open.sprint.tasks.len(), open.sprint.end_date).into());
        }
        let hidden = app.hidden_tasks();
        if hidden > 0 {
            line.push(format!("  Not shown, as their swimlane or column is unknown: {hidden}").yellow());
        }
    }
    line.into()
}

fn footer_line(app: &App) -> Line<'static> {
    if let Some(change) = &app.question {
        let verb = if matches!(change, Change::Archive { .. }) { "Archive" } else { "Delete" };
        let task = app.board().and_then(|board| board.tasks.iter().find(|t| t.id == change.task_id()));
        // First what to press, in case the title is long.
        let text = format!("{verb} this task? y yes, any other key no: {}", task.map_or("", |t| &t.title));
        return Line::from(text).yellow().bold();
    }
    if let Some(error) = &app.error {
        return Line::from(format!("{error}  (Esc)")).red().bold();
    }
    let keys = match app.view {
        View::Board => "arrows select  shift+arrows move  a add  e edit  s sprint  x archive  d delete  tab day  ? help  q quit",
        View::Day => "←→ day  ↑↓ task  t today  e edit  tab board  ? help  q quit",
    };
    Line::from(keys).dim()
}

/// Everything about a task.
pub fn task_lines(app: &App, board: &TohdohBoardData, task: &Task) -> Vec<Line<'static>> {
    let lane = board.contexts.iter().find(|c| c.id == task.context_id).map_or(&task.context_id, |c| &c.name);
    let column = board.columns.iter().find(|c| c.id == task.status).map_or(&task.status, |c| &c.name);
    let mut facts = vec![format!("{lane}, {column}")];
    facts.extend(with_time(&task.start_date, &task.start_time).map(|start| format!("starts {start}")));
    facts.extend(with_time(&task.due_date, &task.due_time).map(|due| format!("due {due}")));
    if let Some(latest) = &app.latest {
        let goal = latest.planning.goals.iter().find(|g| Some(&g.goal.id) == task.goal_id.as_ref());
        facts.extend(goal.map(|g| format!("goal: {}", g.goal.title)));
        if app.in_sprint(&task.id) {
            facts.push("in this sprint".into());
        }
        if let Some(times) = latest.planning.sprint.as_ref().and_then(|s| s.carried.get(&task.id)) {
            facts.push(format!("carried over {times}×"));
        }
    }
    let mut lines = vec![Line::from(task.title.clone()).bold(), Line::from(facts.join(" · ")).fg(Color::Cyan)];
    lines.extend(task.description.lines().map(|line| Line::from(line.to_owned())));
    lines
}

fn draw_help(frame: &mut Frame) {
    let text = Paragraph::new(HELP).wrap(Wrap { trim: false });
    let area = popup(frame.area(), 80, HELP.lines().count() as u16 + 2);
    frame.render_widget(Clear, area);
    frame.render_widget(text.block(Block::bordered().title(" Keys ")), area);
}

/// A box of this size in the middle of `area`, or smaller if it doesn't fit.
pub fn popup(area: Rect, width: u16, height: u16) -> Rect {
    area.centered(Constraint::Length(width.min(area.width)), Constraint::Length(height.min(area.height)))
}
