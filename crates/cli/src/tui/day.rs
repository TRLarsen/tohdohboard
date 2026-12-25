//! The planned and worked time of one day, with a line for each task. The rules
//! are those of the day view in the web app (`web/src/lib/timeline.ts`).

use crate::tui::app::App;
use crate::tui::draw::{fit, task_lines, width};
use crate::tui::server::Snapshot;
use chrono::{DateTime, Days, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::Line;
use tohdohboard_types::{BlockTime, DayPart, Task, TimeBlock, WorkSession};

const DAY: u32 = 24 * 60;

/// When a day starts here.
pub fn midnight(day: NaiveDate) -> DateTime<Local> {
    let start = day.and_time(NaiveTime::MIN);
    // In some places the clocks go forward at midnight.
    (0..=2).find_map(|hours| (start + Duration::hours(hours)).and_local_timezone(Local).earliest()).unwrap_or_else(|| start.and_utc().into())
}

/// When a task becomes late: at the end of the day it is due, unless it has a
/// time. Unset if there is no deadline, or it isn't a date.
pub fn deadline_of(task: &Task) -> Option<NaiveDateTime> {
    let day: NaiveDate = task.due_date.as_ref()?.parse().ok()?;
    let time = task.due_time.as_ref().and_then(|time| NaiveTime::parse_from_str(time, "%H:%M").ok());
    match time {
        Some(time) => Some(day.and_time(time)),
        None => Some(day.checked_add_days(Days::new(1))?.and_time(NaiveTime::MIN)),
    }
}

/// When a task is planned to start: at the beginning of the day, unless it has a
/// time.
fn start_of(task: &Task) -> Option<NaiveDateTime> {
    let day: NaiveDate = task.start_date.as_ref()?.parse().ok()?;
    let time = task.start_time.as_ref().and_then(|time| NaiveTime::parse_from_str(time, "%H:%M").ok());
    Some(day.and_time(time.unwrap_or(NaiveTime::MIN)))
}

/// A stored date for small places, such as `Mar 4`. Has the year if it isn't
/// this one. Text that isn't a date stays as it is.
pub fn short_date(stored: &str, today: NaiveDate) -> String {
    use chrono::Datelike;
    match stored.parse::<NaiveDate>() {
        Ok(date) if date.year() == today.year() => date.format("%b %-d").to_string(),
        Ok(date) => date.format("%b %-d %Y").to_string(),
        Err(_) => stored.to_owned(),
    }
}

/// A line of the day view: a task, or an entry that isn't on the board.
#[derive(Debug)]
pub struct Row<'a> {
    pub title: &'a str,
    /// The swimlane, or what else the line belongs to.
    pub group: &'a str,
    /// Unset for other entries, and for tasks that are no longer on the board.
    pub task: Option<&'a Task>,
    pub blocks: Vec<&'a TimeBlock>,
    pub sessions: Vec<&'a WorkSession>,
}

impl Row<'_> {
    /// The first time that has to do with it.
    fn first_time(&self) -> Option<NaiveDateTime> {
        let blocks = self.blocks.iter().filter_map(|block| match &block.time {
            BlockTime::Fixed { start, .. } => local(start),
            BlockTime::Loose { date, part } => {
                let hour = match part {
                    DayPart::Any | DayPart::Morning => 0,
                    DayPart::Afternoon => 12,
                    DayPart::Evening => 17,
                };
                date.parse::<NaiveDate>().ok()?.and_hms_opt(hour, 0, 0)
            }
        });
        let sessions = self.sessions.iter().filter_map(|session| local(&session.start));
        let task = self.task.into_iter().flat_map(|task| [start_of(task), deadline_of(task)]).flatten();
        blocks.chain(sessions).chain(task).min()
    }
}

/// The lines of a day: entries that aren't tasks, then tasks by swimlane that
/// have planned or worked time, or that are due. The earliest are first.
pub fn rows(latest: &Snapshot, is_done: impl Fn(&Task) -> bool) -> Vec<Row<'_>> {
    let Snapshot { board, blocks, sessions, .. } = latest;
    let mut rows: Vec<Row> = Vec::new();
    for block in blocks.iter().filter(|b| b.task_id.is_none()) {
        match rows.iter_mut().find(|row| row.title == block.title) {
            Some(row) => row.blocks.push(block),
            None => rows.push(Row { title: &block.title, group: "Calendar", task: None, blocks: vec![block], sessions: vec![] }),
        }
    }
    let of_task = |id: &str| {
        let blocks: Vec<_> = blocks.iter().filter(|b| b.task_id.as_deref() == Some(id)).collect();
        let sessions: Vec<_> = sessions.iter().filter(|s| s.task_id == id).collect();
        (blocks, sessions)
    };
    let is_due = |task: &Task| {
        !is_done(task) && deadline_of(task).is_some_and(|deadline| {
            let start = latest.day.and_time(NaiveTime::MIN);
            start < deadline && deadline <= start + Duration::days(1)
        })
    };
    let lanes = board.contexts.iter().map(|c| (Some(&c.id), c.name.as_str())).chain([(None, "Other tasks")]);
    for (lane, group) in lanes {
        let is_in_lane = |task: &&Task| match lane {
            Some(id) => task.context_id == *id,
            None => !board.contexts.iter().any(|c| c.id == task.context_id),
        };
        let first = rows.len();
        for task in board.tasks.iter().filter(is_in_lane) {
            let (blocks, sessions) = of_task(&task.id);
            if !blocks.is_empty() || !sessions.is_empty() || is_due(task) {
                rows.push(Row { title: &task.title, group, task: Some(task), blocks, sessions });
            }
        }
        rows[first..].sort_by_key(Row::first_time);
    }
    for block in blocks {
        let Some(id) = &block.task_id else { continue };
        let is_known = board.tasks.iter().any(|t| t.id == *id)
            || rows.iter().any(|r| r.blocks.iter().any(|b| b.task_id.as_ref() == Some(id)));
        if !is_known {
            let (blocks, sessions) = of_task(id);
            rows.push(Row { title: &block.title, group: "No longer on the board", task: None, blocks, sessions });
        }
    }
    rows
}

/// The time here at a stored RFC 3339 time.
fn local(stored: &str) -> Option<NaiveDateTime> {
    DateTime::parse_from_rfc3339(stored).ok().map(|time| time.with_timezone(&Local).naive_local())
}

/// From when to when something is drawn, in minutes of `day` on the clock, if it
/// is on that day.
fn minutes(day: NaiveDate, start_text: &str, end_text: &str) -> Option<(u32, u32)> {
    let (start, end) = (minute_of(day, local(start_text)?), minute_of(day, local(end_text)?));
    // When the clocks go back, something can end at an earlier time than it starts.
    (elapsed(day, start_text, end_text) > 0).then(|| (start, end.max(start + 1)))
}

/// How many minutes of something are on `day`.
fn elapsed(day: NaiveDate, start: &str, end: &str) -> i64 {
    let [Ok(start), Ok(end)] = [start, end].map(DateTime::parse_from_rfc3339) else { return 0 };
    let (from, to) = (midnight(day).to_utc(), midnight(day + Days::new(1)).to_utc());
    (end.to_utc().min(to) - start.to_utc().max(from)).num_minutes().max(0)
}

/// The minute of `day` at `time`, or the nearest one.
fn minute_of(day: NaiveDate, time: NaiveDateTime) -> u32 {
    match time.date().cmp(&day) {
        std::cmp::Ordering::Less => 0,
        std::cmp::Ordering::Equal => time.hour() * 60 + time.minute(),
        std::cmp::Ordering::Greater => DAY,
    }
}

fn planned(day: NaiveDate, block: &TimeBlock) -> Option<(u32, u32)> {
    match &block.time {
        BlockTime::Fixed { start, end, .. } => minutes(day, start, end),
        BlockTime::Loose { .. } => None,
    }
}

/// How many minutes were planned and worked on a day. Time shared with other
/// tasks counts in part.
fn totals(day: NaiveDate, row: &Row) -> (i64, i64) {
    let planned = row.blocks.iter().map(|block| match &block.time {
        BlockTime::Fixed { start, end, .. } => elapsed(day, start, end),
        BlockTime::Loose { .. } => 0,
    });
    let parts = row.sessions.iter().flat_map(|s| &s.parts);
    let worked: f64 = parts.map(|p| elapsed(day, &p.start, &p.end) as f64 / p.split_between.max(1) as f64).sum();
    (planned.sum(), worked.round() as i64)
}

/// The first and the last hour to show: from 8 to 20, and any others in which
/// something starts or ends, or that it is now.
fn hours(day: NaiveDate, rows: &[Row], now: NaiveDateTime) -> (u32, u32) {
    let mut times = vec![Some(now).filter(|now| now.date() == day)];
    for row in rows {
        for block in &row.blocks {
            if let BlockTime::Fixed { start, end, .. } = &block.time
                && !is_backdrop(block)
            {
                times.extend([local(start), local(end)]);
            }
        }
        for session in &row.sessions {
            times.push(local(&session.start));
            times.extend(session.end.as_deref().map(local));
        }
        times.push(row.task.filter(|t| t.due_time.is_some()).and_then(deadline_of).filter(|due| due.date() == day));
    }
    let (mut from, mut to) = (8, 20);
    for time in times.into_iter().flatten().filter(|time| time.date() >= day) {
        if time.date() == day {
            from = from.min(time.hour());
        }
        to = to.max(minute_of(day, time).div_ceil(60));
    }
    (from, to)
}

/// Whether an entry is a long one that tasks are planned within, such as "Sleep".
/// It doesn't stretch the hours that are shown.
fn is_backdrop(block: &TimeBlock) -> bool {
    let BlockTime::Fixed { start, end, .. } = &block.time else { return false };
    let is_long = local(start).zip(local(end)).is_some_and(|(start, end)| end - start >= Duration::hours(4));
    block.task_id.is_none() && is_long
}

/// `90` as `1h30`.
fn duration(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, rest) => format!("{rest}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, rest) => format!("{hours}h{rest:02}"),
    }
}

/// Where minutes of the day are drawn.
struct Scale {
    x: u16,
    width: u16,
    from: u32,
    to: u32,
}

impl Scale {
    fn column(&self, minute: u32) -> u16 {
        let (from, to) = (self.from * 60, self.to * 60);
        let done = f64::from(minute.clamp(from, to) - from) / f64::from(to - from);
        (done * f64::from(self.width)).round() as u16
    }

    /// The columns of a span. A short one still gets one; one outside the hours
    /// that are shown gets none.
    fn columns(&self, (start, end): (u32, u32)) -> std::ops::Range<u16> {
        if end <= self.from * 60 || start >= self.to * 60 {
            return 0..0;
        }
        let first = self.column(start).min(self.width.saturating_sub(1));
        first..self.column(end).max(first + 1)
    }
}

/// Draws the day, and returns the details of the selected line.
pub fn draw(app: &App, latest: &Snapshot, area: Rect, buf: &mut Buffer) -> Vec<Line<'static>> {
    let day = app.day;
    let is_today = day == app.now().date_naive();
    let title = format!("{}{}", day.format("%A, %B %-d, %Y"), if is_today { " (today)" } else { "" });
    buf.set_stringn(area.x, area.y, title, area.width.into(), Modifier::BOLD);
    let Some(rows) = app.day_rows() else {
        buf.set_stringn(area.x, area.bottom().saturating_sub(1).min(area.y + 2), "Loading…", area.width.into(), Style::new());
        return Vec::new();
    };
    if rows.is_empty() {
        buf.set_stringn(area.x, area.bottom().saturating_sub(1).min(area.y + 2), "Nothing is planned, due or worked on.", area.width.into(), Style::new());
        return Vec::new();
    }
    if area.height < 3 || area.width < 40 {
        return Vec::new();
    }

    let titles = (area.width / 3).min(36);
    let sums = 14;
    let (from, to) = hours(day, &rows, app.now().naive_local());
    let scale = Scale { x: area.x + titles + 1, width: area.width - titles - sums - 2, from, to };
    let sums_x = scale.x + scale.width + 1;
    buf.set_string(sums_x, area.y + 1, "plan / worked", Modifier::DIM);
    let step = [1, 2, 3, 4, 6, 12].into_iter().find(|step| scale.column((from + step) * 60) >= 6).unwrap_or(12);
    for hour in (from..to).filter(|hour| (hour - from) % step == 0) {
        let x = scale.column(hour * 60);
        if x + 5 <= scale.width {
            buf.set_string(scale.x + x, area.y + 1, format!("{hour:02}:00"), Modifier::DIM);
        }
    }

    let selected = app.day_row.min(rows.len() - 1);
    // The name of a group before its first row.
    let mut lines: Vec<(Option<&str>, usize)> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if index == 0 || rows[index - 1].group != row.group {
            lines.push((Some(row.group), index));
        }
        lines.push((None, index));
    }
    let selected_line = lines.iter().position(|line| *line == (None, selected)).unwrap_or(0);
    let height = usize::from(area.height - 2);
    let top = selected_line.saturating_sub(height / 2).min(lines.len().saturating_sub(height));
    let now = is_today.then(|| minute_of(day, app.now().naive_local()));
    for ((group, index), y) in lines.into_iter().skip(top).take(height).zip(area.y + 2..) {
        if let Some(group) = group {
            buf.set_string(area.x, y, fit(group, area.width), Style::new().fg(Color::Cyan).bold());
            continue;
        }
        let row = &rows[index];
        let style = if index == selected { Style::new().reversed() } else { Style::new() };
        let loose = row.blocks.iter().find_map(|b| match &b.time {
            BlockTime::Loose { part, .. } => Some(part_name(*part)),
            BlockTime::Fixed { .. } => None,
        });
        let title = match loose {
            Some(part) => format!("  {} ({part})", fit(row.title, titles.saturating_sub(width(part) + 5))),
            None => format!("  {}", row.title),
        };
        buf.set_style(Rect::new(area.x, y, titles, 1), style);
        buf.set_string(area.x, y, fit(&title, titles), style);
        draw_bar(day, row, &scale, now, y, buf);
        let (planned, worked) = totals(day, row);
        let text = match (planned, worked) {
            (0, 0) => String::new(),
            (_, 0) => duration(planned),
            _ => format!("{} / {}", if planned > 0 { duration(planned) } else { "–".into() }, duration(worked)),
        };
        buf.set_string(sums_x, y, fit(&text, sums), Style::new());
    }
    details(app, latest, &rows[selected])
}

fn draw_bar(day: NaiveDate, row: &Row, scale: &Scale, now: Option<u32>, y: u16, buf: &mut Buffer) {
    let deadline = row.task.and_then(deadline_of);
    let due = deadline.map(|time| minute_of(day, time));
    let mut upper = vec![None; scale.width.into()];
    let mut lower = vec![None; scale.width.into()];
    for block in &row.blocks {
        let color = if block.task_id.is_some() { Color::Blue } else { Color::Gray };
        for x in planned(day, block).map(|span| scale.columns(span)).into_iter().flatten() {
            upper[usize::from(x)] = Some(color);
        }
    }
    for part in row.sessions.iter().flat_map(|s| &s.parts) {
        let Some((start, end)) = minutes(day, &part.start, &part.end) else { continue };
        let late_from = due.unwrap_or(DAY).clamp(start, end);
        for (span, color) in [((start, late_from), Color::Green), ((late_from, end), Color::Red)] {
            for x in (span.0 < span.1).then(|| scale.columns(span)).into_iter().flatten() {
                lower[usize::from(x)] = Some(color);
            }
        }
    }
    for (offset, colors) in upper.into_iter().zip(lower).enumerate() {
        let (symbol, style) = match colors {
            (Some(planned), Some(worked)) => ("▀", Style::new().fg(planned).bg(worked)),
            (Some(planned), None) => ("▀", Style::new().fg(planned)),
            (None, Some(worked)) => ("▄", Style::new().fg(worked)),
            (None, None) => continue,
        };
        buf.set_string(scale.x + offset as u16, y, symbol, style);
    }
    let mut mark = |minute: u32, symbol: &str, color| {
        if (scale.from * 60..=scale.to * 60).contains(&minute) {
            let x = scale.x + scale.column(minute).min(scale.width.saturating_sub(1));
            buf[(x, y)].set_symbol(symbol).set_fg(color);
        }
    };
    if let Some(now) = now {
        mark(now, "│", Color::Yellow);
    }
    let is_due_today = deadline.is_some_and(|time| {
        let start = day.and_time(NaiveTime::MIN);
        start < time && time <= start + Duration::days(1)
    });
    if let Some(due) = due.filter(|_| is_due_today) {
        // The end of the day may be after the last hour.
        mark(due.min(scale.to * 60), "◆", Color::Magenta);
    }
}

fn part_name(part: DayPart) -> &'static str {
    match part {
        DayPart::Any => "any time",
        DayPart::Morning => "morning",
        DayPart::Afternoon => "afternoon",
        DayPart::Evening => "evening",
    }
}

/// The task of a line, and its times.
fn details(app: &App, latest: &Snapshot, row: &Row) -> Vec<Line<'static>> {
    let mut lines = match row.task {
        Some(task) => task_lines(app, &latest.board, task),
        None => vec![Line::from(row.title.to_owned()).bold(), Line::from(row.group.to_owned()).fg(Color::Cyan)],
    };
    let clock = |stored: &str| local(stored).map_or_else(|| stored.to_owned(), |time| time.format("%H:%M").to_string());
    let mut times: Vec<_> = row
        .blocks
        .iter()
        .map(|block| {
            let when = match &block.time {
                BlockTime::Fixed { start, end, .. } => format!("{}–{}", clock(start), clock(end)),
                BlockTime::Loose { part, .. } => part_name(*part).to_owned(),
            };
            Line::from(format!("Planned {when} {}", block.note))
        })
        .collect();
    times.extend(row.sessions.iter().map(|session| {
        let end = session.end.as_deref().map_or_else(|| "now".to_owned(), clock);
        let edited = if session.edited { " (corrected)" } else { "" };
        Line::from(format!("Worked {}–{end}{edited}", clock(&session.start)))
    }));
    // Before the description, which may be long.
    lines.splice(2..2, times);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_is_counted_as_it_passes_and_only_on_that_day() {
        let day: NaiveDate = "2026-03-04".parse().unwrap();
        let at = |minutes| (midnight(day) + Duration::minutes(minutes)).to_rfc3339();
        assert_eq!(elapsed(day, &at(-60), &at(90)), 90);
        assert_eq!(elapsed(day, &at(-60), &at(0)), 0);
        assert_eq!(minutes(day, &at(-60), &at(0)), None);
        assert_eq!(minutes(day, &at(23 * 60), &at(25 * 60)), Some((23 * 60, DAY)));
    }

    /// Run it with `TZ=America/Denver`; elsewhere the clocks don't change then.
    #[test]
    fn clocks_that_change_dont_change_how_long_something_takes() {
        for (day, start, end, length) in [
            ("2026-03-08", "2026-03-08T01:00:00-07:00", "2026-03-08T04:00:00-06:00", 120),
            ("2026-11-01", "2026-11-01T01:30:00-06:00", "2026-11-01T01:15:00-07:00", 45),
        ] {
            let day = day.parse().unwrap();
            let is_there = local(start).unwrap().to_string() == start[..19].replace('T', " ");
            if is_there {
                assert_eq!(elapsed(day, start, end), length);
                assert!(minutes(day, start, end).is_some_and(|(start, end)| start < end));
            }
        }
    }
}
