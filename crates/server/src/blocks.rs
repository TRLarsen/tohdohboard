//! Time blocks: the rules, as functions over [`Blocks`]. Like
//! [`planning`](crate::planning), without I/O.

use std::collections::HashSet;

use chrono::{DateTime, Datelike, Days, Duration, FixedOffset, NaiveDate, SecondsFormat, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tohdohboard_types::{BlockChanges, BlockTime, NewBlock, Repeat, RepeatScope, TimeBlock, Weekday};

use crate::archive::{task_id, timestamp};
use crate::focus::lane_ids;
use crate::planning::{Refusal, new_id, parse_date};

/// The version of the `blocks.json` format that this server writes.
pub const FORMAT_VERSION: u32 = 1;

/// The document stored in `blocks.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocks {
    /// See [`FORMAT_VERSION`].
    pub format_version: u32,
    /// All time blocks, in the order they were created.
    #[serde(default)]
    pub blocks: Vec<TimeBlock>,
    /// Which swimlanes the events of outside calendars focus.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub event_lanes: Vec<EventRule>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Which swimlanes the events with a title in one calendar focus.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventRule {
    /// The calendar of the events.
    pub calendar_id: String,
    /// Their title. Capital letters don't matter.
    pub title: String,
    /// Ids of the swimlanes.
    pub context_ids: Vec<String>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Blocks {
    fn default() -> Self {
        Self {
            format_version: FORMAT_VERSION,
            blocks: Vec::new(),
            event_lanes: Vec::new(),
            extra: Map::new(),
        }
    }
}

type Result<T> = std::result::Result<T, Refusal>;

fn invalid<T>(text: impl Into<String>) -> Result<T> {
    Err(Refusal::Invalid(text.into()))
}

/// The period a client asks for, as it is in the URL: `start` and `end` as
/// RFC 3339 with an offset.
#[derive(Debug, Deserialize)]
pub struct Period {
    start: String,
    end: String,
}

/// The longest period that can be asked for at once.
const MAX_DAYS: i64 = 100;

impl Period {
    /// Checks the period and returns its start and end.
    ///
    /// # Errors
    ///
    /// Refuses times in another form, an end that isn't after the start, and
    /// periods of more than 100 days.
    pub fn parse(&self) -> Result<Span> {
        let span = Span {
            start: parse_time(&self.start)?,
            end: parse_time(&self.end)?,
        };
        if !(1..=MAX_DAYS * 24 * 60).contains(&(span.end - span.start).num_minutes()) {
            return invalid(format!("Ask for a period of at most {MAX_DAYS} days."));
        }
        Ok(span)
    }
}

/// A checked [`Period`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    /// When it starts.
    pub start: DateTime<FixedOffset>,
    /// When it is over.
    pub end: DateTime<FixedOffset>,
}

/// Which entries of a repeating block a request is about, as in its URL. Not
/// needed for a block that doesn't repeat.
#[derive(Debug, Deserialize)]
pub struct Selection {
    /// The day of the entry, as `YYYY-MM-DD` in the block's time zone.
    date: Option<String>,
    scope: Option<RepeatScope>,
}

/// The blocks that are at least partly in `span`, with a copy of a repeating
/// block for each time. Loose blocks count by their date, in the time zone that
/// the span is given in.
pub fn within(blocks: Vec<TimeBlock>, span: &Span) -> Vec<TimeBlock> {
    let first = span.start.date_naive();
    let last = (span.end - Duration::seconds(1)).date_naive();
    let is_within = |block: &TimeBlock| match &block.time {
        BlockTime::Loose { date, .. } => first.to_string() <= *date && *date <= last.to_string(),
        BlockTime::Fixed { start, end, .. } => match (parse_time(start), parse_time(end)) {
            (Ok(start), Ok(end)) => start < span.end && end > span.start,
            _ => false,
        },
    };
    let on_each_day = |block: TimeBlock| {
        if block.repeat.is_none() {
            return vec![block];
        }
        // A block can last a day, and be in a time zone in which the date differs.
        let days = (first - Days::new(2)).iter_days().take_while(|day| *day <= last + Days::new(1));
        days.filter(|day| occurs_on(&block, *day))
            .filter_map(|day| Some(TimeBlock { time: on_day(&block.time, day).ok()?, ..block.clone() }))
            .collect()
    };
    blocks.into_iter().flat_map(on_each_day).filter(is_within).collect()
}

/// Whether a repeating block has an entry on `day`.
fn occurs_on(block: &TimeBlock, day: NaiveDate) -> bool {
    let Some(repeat) = &block.repeat else { return false };
    let text = day.to_string();
    first_day(&block.time).is_ok_and(|first| first <= day && is_repeat_day(repeat, first, day))
        && repeat.until.as_ref().is_none_or(|until| text <= *until)
        && !block.skipped.contains(&text)
}

/// Whether `day` is one that `repeat` means. Weeks count from the one with `from`.
fn is_repeat_day(repeat: &Repeat, from: NaiveDate, day: NaiveDate) -> bool {
    match repeat.month_day {
        Some(wanted) => {
            let is_last = (day + Days::new(1)).day() == 1;
            day.day() == u32::from(wanted) || (is_last && day.day() < u32::from(wanted))
        }
        None => {
            let weeks_later = (monday_of(day) - monday_of(from)).num_weeks();
            repeat.days.contains(&weekday(day)) && weeks_later % i64::from(weeks(repeat)) == 0
        }
    }
}

/// Every how many weeks it repeats.
fn weeks(repeat: &Repeat) -> u8 {
    repeat.weeks.unwrap_or(1).max(1)
}

fn monday_of(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.weekday().num_days_from_monday().into())
}

fn weekday(day: NaiveDate) -> Weekday {
    use Weekday::{Fri, Mon, Sat, Sun, Thu, Tue, Wed};
    [Mon, Tue, Wed, Thu, Fri, Sat, Sun][day.weekday().num_days_from_monday() as usize]
}

/// The day on which `time` starts, in its own time zone.
fn first_day(time: &BlockTime) -> Result<NaiveDate> {
    match time {
        BlockTime::Loose { date, .. } => parse_date(date),
        BlockTime::Fixed { start, time_zone, .. } => {
            Ok(parse_time(start)?.with_timezone(&parse_zone(time_zone)?).date_naive())
        }
    }
}

/// The same local time on another day.
fn on_day(time: &BlockTime, day: NaiveDate) -> Result<BlockTime> {
    let (start, end, time_zone) = match time {
        BlockTime::Loose { part, .. } => {
            return Ok(BlockTime::Loose { date: day.to_string(), part: *part });
        }
        BlockTime::Fixed { start, end, time_zone } => (parse_time(start)?, parse_time(end)?, time_zone),
    };
    let zone = parse_zone(time_zone)?;
    let (local_start, local_end) = (start.with_timezone(&zone).naive_local(), end.with_timezone(&zone).naive_local());
    let moved_by = day - local_start.date();
    let new_start = local_time(zone, local_start + moved_by);
    let mut new_end = local_time(zone, local_end + moved_by);
    if new_end <= new_start {
        // The clocks change in between.
        new_end = new_start + (end - start);
    }
    let text = |time: DateTime<Tz>| time.to_rfc3339_opts(SecondsFormat::Secs, false);
    Ok(BlockTime::Fixed { start: text(new_start), end: text(new_end), time_zone: time_zone.clone() })
}

/// A local time that is skipped when the clocks go forward becomes an hour
/// later. Of one that happens twice, the first counts.
fn local_time(zone: Tz, local: chrono::NaiveDateTime) -> DateTime<Tz> {
    zone.from_local_datetime(&local)
        .earliest()
        .or_else(|| zone.from_local_datetime(&(local + Duration::hours(1))).earliest())
        .unwrap_or_else(|| zone.from_utc_datetime(&local))
}

fn parse_zone(name: &str) -> Result<Tz> {
    name.parse().map_err(|_| Refusal::Invalid(format!("'{name}' is not a known time zone.")))
}

/// Checks the days on which a block repeats, and moves `time` to the first.
fn first_time(time: BlockTime, repeat: Option<Repeat>) -> Result<(BlockTime, Option<Repeat>)> {
    let Some(mut repeat) = repeat.filter(|r| !r.days.is_empty() || r.month_day.is_some()) else {
        return Ok((time, None));
    };
    repeat.days.sort_unstable();
    repeat.days.dedup();
    if repeat.month_day.is_some_and(|day| !(1..=31).contains(&day)) {
        return invalid("The day of the month must be from 1 to 31.");
    }
    if repeat.month_day.is_some() && !(repeat.days.is_empty() && repeat.weeks.is_none()) {
        return invalid("Choose either days of the week or a day of the month.");
    }
    if repeat.weeks.is_some_and(|weeks| !(1..=52).contains(&weeks)) {
        return invalid("The number of weeks must be from 1 to 52.");
    }
    repeat.weeks = repeat.weeks.filter(|weeks| *weeks > 1);
    let from = first_day(&time)?;
    // The days of this week may have passed, so the first can be in the next one that counts.
    let days = if repeat.month_day.is_some() { 31 } else { 7 * (usize::from(weeks(&repeat)) + 1) };
    let Some(first) = from.iter_days().take(days).find(|day| is_repeat_day(&repeat, from, *day)) else {
        return Ok((time, None));
    };
    if let Some(until) = &repeat.until
        && parse_date(until)? < first
    {
        return invalid("The last day must not be before the first.");
    }
    Ok((on_day(&time, first)?, Some(repeat)))
}

/// Creates a block for a task on `board`, or for something else.
pub fn add(blocks: &mut Blocks, new: NewBlock, board: &Value, now: DateTime<Utc>) -> Result<TimeBlock> {
    check_time(&new.time)?;
    let title = match &new.task_id {
        Some(id) => {
            let tasks = board.get("tasks").and_then(Value::as_array);
            let task = tasks.into_iter().flatten().find(|t| task_id(t) == Some(id));
            let Some(task) = task else {
                return invalid("This task is no longer on the board.");
            };
            task.get("title").and_then(Value::as_str).unwrap_or_default().to_owned()
        }
        None => check_title(&new.title.unwrap_or_default())?,
    };
    let (time, repeat) = first_time(new.time, new.repeat)?;
    let context_ids = match new.context_ids {
        Some(ids) if new.task_id.is_none() => check_lanes(ids, &[], board)?,
        _ => Vec::new(),
    };
    let block = TimeBlock {
        id: new_id(),
        task_id: new.task_id,
        title,
        note: new.note.unwrap_or_default().trim().to_owned(),
        context_ids,
        time,
        repeat,
        skipped: Vec::new(),
        created_at: timestamp(now),
        updated_at: timestamp(now),
        extra: Map::new(),
    };
    blocks.blocks.push(block.clone());
    Ok(block)
}

/// Changes the given fields of a block, or of the selected entries of a
/// repeating one. Returns the changed block, which is a new one if only a part
/// of the entries changed.
pub fn change(blocks: &mut Blocks, id: &str, selection: &Selection, changes: BlockChanges, board: &Value, now: DateTime<Utc>) -> Result<TimeBlock> {
    let index = position(blocks, id)?;
    let selected = select(&blocks.blocks[index], selection)?;
    let mut block = blocks.blocks[index].clone();

    if let Some((day, scope)) = selected {
        block.time = on_day(&block.time, day)?;
        match scope {
            RepeatScope::One if changes.repeat.is_some() => {
                return invalid("Change this and later entries to change how they repeat.");
            }
            RepeatScope::One => {
                block.repeat = None;
                block.skipped.clear();
            }
            RepeatScope::Later => {
                let from = day.to_string();
                block.skipped.retain(|date| *date >= from);
            }
        }
    }
    block.title = match changes.title {
        Some(_) if block.task_id.is_some() => {
            return invalid("The title of this block comes from its task.");
        }
        Some(title) => check_title(&title)?,
        None => block.title,
    };
    if let Some(note) = changes.note {
        block.note = note.trim().to_owned();
    }
    if let Some(ids) = changes.context_ids {
        if block.task_id.is_some() {
            return invalid("The swimlane of this block comes from its task.");
        }
        block.context_ids = check_lanes(ids, &block.context_ids, board)?;
    }
    if let Some(time) = changes.time {
        check_time(&time)?;
        if let (Some(repeat), Some((day, _))) = (&mut block.repeat, selected) {
            // Moving the Tuesdays to Wednesday; every day stays every day.
            let new_day = first_day(&time)?;
            if repeat.month_day.is_some() && new_day != day {
                repeat.month_day = Some(new_day.day() as u8);
            } else if repeat.days.len() < 7 && new_day != day {
                let (old, new) = (weekday(day), weekday(new_day));
                repeat.days.iter_mut().filter(|d| **d == old).for_each(|d| *d = new);
            }
        }
        block.time = time;
    }
    (block.time, block.repeat) = first_time(block.time, changes.repeat.or(block.repeat))?;
    if block.repeat.is_none() {
        block.skipped.clear();
    }
    block.updated_at = timestamp(now);

    if let Some((day, scope)) = selected
        && take_out(&mut blocks.blocks[index], day, scope, now)
    {
        block.id = new_id();
        block.created_at = timestamp(now);
        blocks.blocks.push(block.clone());
        return Ok(block);
    }
    blocks.blocks[index] = block.clone();
    Ok(block)
}

/// Deletes a block, or the selected entries of a repeating one.
pub fn delete(blocks: &mut Blocks, id: &str, selection: &Selection, now: DateTime<Utc>) -> Result<()> {
    let index = position(blocks, id)?;
    let keeps_entries = match select(&blocks.blocks[index], selection)? {
        Some((day, scope)) => take_out(&mut blocks.blocks[index], day, scope, now),
        None => false,
    };
    if !keeps_entries {
        blocks.blocks.remove(index);
    }
    Ok(())
}

fn position(blocks: &Blocks, id: &str) -> Result<usize> {
    blocks.blocks.iter().position(|b| b.id == id).ok_or_else(not_found)
}

/// The day and scope that `selection` means, or `None` if the block doesn't
/// repeat.
fn select(block: &TimeBlock, selection: &Selection) -> Result<Option<(NaiveDate, RepeatScope)>> {
    if block.repeat.is_none() {
        return Ok(None);
    }
    let (Some(date), Some(scope)) = (&selection.date, selection.scope) else {
        return invalid("This entry repeats. Choose which of them to change.");
    };
    let day = parse_date(date)?;
    if occurs_on(block, day) { Ok(Some((day, scope))) } else { Err(not_found()) }
}

/// Takes entries out of a repeating block. Returns whether any are left; if not,
/// the block is unchanged.
fn take_out(block: &mut TimeBlock, day: NaiveDate, scope: RepeatScope, now: DateTime<Utc>) -> bool {
    let mut rest = block.clone();
    match scope {
        RepeatScope::One => rest.skipped.push(day.to_string()),
        RepeatScope::Later => {
            if let Some(repeat) = &mut rest.repeat {
                repeat.until = Some((day - Days::new(1)).to_string());
            }
            let from = day.to_string();
            rest.skipped.retain(|date| *date < from);
        }
    }
    if !has_entries(&rest) {
        return false;
    }
    rest.updated_at = timestamp(now);
    *block = rest;
    true
}

fn has_entries(block: &TimeBlock) -> bool {
    let Some(repeat) = &block.repeat else { return true };
    // Each stretch of this many days has an entry, unless it was skipped.
    let stretch = if repeat.month_day.is_some() { 31 } else { 7 * usize::from(weeks(repeat)) };
    let limit = stretch * (block.skipped.len() + 1);
    let until = repeat.until.as_deref().map(parse_date);
    first_day(&block.time).is_ok_and(|first| {
        let in_time = |day: &NaiveDate| until.as_ref().is_none_or(|u| u.as_ref().is_ok_and(|u| day <= u));
        first.iter_days().take(limit).take_while(in_time).any(|day| occurs_on(block, day))
    })
}

fn not_found() -> Refusal {
    Refusal::NotFound("This time block doesn't exist any more.".into())
}

fn check_title(title: &str) -> Result<String> {
    match title.trim() {
        "" => invalid("Choose a task or give a title."),
        title => Ok(title.to_owned()),
    }
}

/// Checks that these swimlanes are on the board, and removes repeated ones. Those
/// in `old` that were deleted since are left out: the client may not know yet.
pub(crate) fn check_lanes(mut ids: Vec<String>, old: &[String], board: &Value) -> Result<Vec<String>> {
    let mut seen = HashSet::new();
    let on_board = lane_ids(board);
    ids.retain(|id| seen.insert(id.clone()) && (on_board.contains(&id.as_str()) || !old.contains(id)));
    if ids.iter().any(|id| !on_board.contains(&id.as_str())) {
        return invalid("This swimlane is no longer on the board.");
    }
    Ok(ids)
}

fn check_time(time: &BlockTime) -> Result<()> {
    match time {
        BlockTime::Loose { date, .. } => parse_date(date).map(|_| ()),
        BlockTime::Fixed { start, end, time_zone } => {
            let length = parse_time(end)? - parse_time(start)?;
            if length.num_minutes() < 1 {
                return invalid("The end must be after the start.");
            }
            if length.num_hours() > 24 {
                return invalid("A time block can last at most 24 hours.");
            }
            if time_zone.trim().is_empty() {
                return invalid("The time zone is missing.");
            }
            Ok(())
        }
    }
}

pub(crate) fn parse_time(text: &str) -> Result<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(text)
        .map_err(|_| Refusal::Invalid(format!("'{text}' is not a time in the form 2026-01-02T09:00:00-07:00.")))
}
