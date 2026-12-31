//! Time blocks: the rules, as functions over [`Blocks`]. Like
//! [`planning`](crate::planning), without I/O.

use chrono::{DateTime, FixedOffset, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tohdohboard_types::{BlockChanges, BlockTime, NewBlock, TimeBlock};

use crate::archive::{task_id, timestamp};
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
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Blocks {
    fn default() -> Self {
        Self {
            format_version: FORMAT_VERSION,
            blocks: Vec::new(),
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

/// The blocks that are at least partly in `span`. Loose blocks count by their
/// date, in the time zone that the span is given in.
pub fn within(blocks: Vec<TimeBlock>, span: &Span) -> Vec<TimeBlock> {
    let first = span.start.date_naive().to_string();
    let last = (span.end - chrono::Duration::seconds(1)).date_naive().to_string();
    let is_within = |block: &TimeBlock| match &block.time {
        BlockTime::Loose { date, .. } => first <= *date && *date <= last,
        BlockTime::Fixed { start, end, .. } => match (parse_time(start), parse_time(end)) {
            (Ok(start), Ok(end)) => start < span.end && end > span.start,
            _ => false,
        },
    };
    blocks.into_iter().filter(is_within).collect()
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
    let block = TimeBlock {
        id: new_id(),
        task_id: new.task_id,
        title,
        time: new.time,
        created_at: timestamp(now),
        updated_at: timestamp(now),
        extra: Map::new(),
    };
    blocks.blocks.push(block.clone());
    Ok(block)
}

/// Changes the given fields of a block.
pub fn change(blocks: &mut Blocks, id: &str, changes: BlockChanges, now: DateTime<Utc>) -> Result<TimeBlock> {
    let block = blocks.blocks.iter_mut().find(|b| b.id == id).ok_or_else(not_found)?;
    let title = match changes.title {
        Some(_) if block.task_id.is_some() => {
            return invalid("The title of this block comes from its task.");
        }
        Some(title) => check_title(&title)?,
        None => block.title.clone(),
    };
    if let Some(time) = changes.time {
        check_time(&time)?;
        block.time = time;
    }
    block.title = title;
    block.updated_at = timestamp(now);
    Ok(block.clone())
}

/// Deletes a block.
pub fn delete(blocks: &mut Blocks, id: &str) -> Result<()> {
    let before = blocks.blocks.len();
    blocks.blocks.retain(|b| b.id != id);
    if blocks.blocks.len() == before { Err(not_found()) } else { Ok(()) }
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

fn parse_time(text: &str) -> Result<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(text)
        .map_err(|_| Refusal::Invalid(format!("'{text}' is not a time in the form 2026-01-02T09:00:00-07:00.")))
}
