//! Worked time: the rules, as functions without I/O.
//!
//! A task is worked on while it is in the column for work ([`moves`]). That can
//! be corrected by hand; the corrections are kept apart from the history, in
//! `worked.json`.
//!
//! When several tasks are worked on at once, each hour counts only once:
//!
//! * A long task pauses for a short one that starts and ends within it.
//! * Any other time is split evenly between the tasks.
//!
//! [`moves`]: crate::moves

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tohdohboard_types::{NewWork, WorkChanges, WorkPart, WorkSession};

use crate::archive::{task_id, timestamp};
use crate::blocks::Span;
use crate::moves::Stay;
use crate::planning::{Refusal, new_id};

/// The version of the `worked.json` format that this server writes.
pub const FORMAT_VERSION: u32 = 1;

/// The document stored in `worked.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Corrections {
    /// See [`FORMAT_VERSION`].
    pub format_version: u32,
    /// The sessions that were changed, removed or added by hand.
    #[serde(default)]
    pub sessions: Vec<Correction>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Corrections {
    fn default() -> Self {
        Self { format_version: FORMAT_VERSION, sessions: Vec::new(), extra: Map::new() }
    }
}

/// A session that was changed, removed or added by hand.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Correction {
    /// The id of the recorded session it replaces, or a new one.
    pub id: String,
    /// Id of the task.
    pub task_id: String,
    /// The start (RFC 3339 UTC).
    pub start: String,
    /// The end (RFC 3339 UTC). Missing if it is as recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// The task was not worked on then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

type Result<T> = std::result::Result<T, Refusal>;

fn invalid<T>(text: &str) -> Result<T> {
    Err(Refusal::Invalid(text.into()))
}

/// A session before it is split with others.
#[derive(Debug, Clone)]
struct Session {
    id: String,
    task_id: String,
    start: DateTime<Utc>,
    end: Option<DateTime<Utc>>,
    edited: bool,
}

impl Session {
    fn end_by(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        self.end.unwrap_or(now).max(self.start)
    }
}

/// A recorded session has no id in the history, but its task and start are
/// unique.
fn recorded_id(stay: &Stay) -> String {
    format!("{}@{}", stay.task_id, timestamp(stay.start))
}

/// The recorded sessions with the corrections applied, by their start.
fn sessions(recorded: &[Stay], corrections: &Corrections) -> Vec<Session> {
    let mut sessions: Vec<_> = recorded
        .iter()
        .map(|stay| Session {
            id: recorded_id(stay),
            task_id: stay.task_id.clone(),
            start: stay.start,
            end: stay.end,
            edited: false,
        })
        .collect();
    for correction in &corrections.sessions {
        let found = sessions.iter().position(|s| s.id == correction.id);
        let recorded = found.map(|index| sessions.remove(index));
        let Ok(start) = parse_time(&correction.start) else { continue };
        let end = match &correction.end {
            Some(end) => parse_time(end).ok(),
            // Without the recorded session, its end is unknown.
            None if recorded.is_none() => continue,
            None => recorded.and_then(|r| r.end),
        };
        if !correction.removed {
            let (id, task_id) = (correction.id.clone(), correction.task_id.clone());
            sessions.push(Session { id, task_id, start, end, edited: true });
        }
    }
    sessions.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
    sessions
}

/// The sessions that are at least partly in `span`.
pub fn within(recorded: &[Stay], corrections: &Corrections, span: &Span, now: DateTime<Utc>) -> Vec<WorkSession> {
    let all = sessions(recorded, corrections);
    let shown = all.iter().filter(|s| s.start < span.end && s.end.is_none_or(|end| end > span.start));
    shown
        .map(|session| {
            // Only these can change what counts of it.
            let overlapping: Vec<_> = all.iter().filter(|other| overlap(session, other, now)).collect();
            WorkSession {
                id: session.id.clone(),
                task_id: session.task_id.clone(),
                start: timestamp(session.start),
                end: session.end.map(timestamp),
                edited: session.edited,
                parts: parts(session, &overlapping, now),
            }
        })
        .collect()
}

fn overlap(a: &Session, b: &Session, now: DateTime<Utc>) -> bool {
    a.start < b.end_by(now) && b.start < a.end_by(now)
}

/// Whether `long` pauses for `short`: it is within it, and takes up to half an
/// hour or less than a quarter of the time.
fn pauses_for(long: &Session, short: &Session, now: DateTime<Utc>) -> bool {
    let length = |s: &Session| s.end_by(now) - s.start;
    long.start <= short.start
        && short.end_by(now) <= long.end_by(now)
        && length(short) < length(long)
        && (length(short) <= Duration::minutes(30) || length(short) * 4 < length(long))
}

/// What counts of `session`, given all sessions that overlap it, itself
/// included.
fn parts(session: &Session, overlapping: &[&Session], now: DateTime<Utc>) -> Vec<WorkPart> {
    let (start, end) = (session.start, session.end_by(now));
    let mut times: Vec<_> = overlapping.iter().flat_map(|s| [s.start, s.end_by(now)]).collect();
    times.retain(|time| start <= *time && *time <= end);
    times.sort_unstable();
    times.dedup();
    let mut parts: Vec<(DateTime<Utc>, DateTime<Utc>, usize)> = Vec::new();
    for pair in times.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let active: Vec<_> = overlapping.iter().filter(|s| s.start <= from && to <= s.end_by(now)).collect();
        let is_paused = |s: &Session| active.iter().any(|other| pauses_for(s, other, now));
        if is_paused(session) {
            continue;
        }
        let split_between = active.iter().filter(|s| !is_paused(s)).count();
        match parts.last_mut() {
            Some((_, last_end, last_split)) if *last_end == from && *last_split == split_between => *last_end = to,
            _ => parts.push((from, to, split_between)),
        }
    }
    let part = |(start, end, split_between)| WorkPart { start: timestamp(start), end: timestamp(end), split_between };
    parts.into_iter().map(part).collect()
}

/// Adds worked time that wasn't recorded, for a task on `board`.
pub fn add(corrections: &mut Corrections, recorded: &[Stay], new: &NewWork, board: &Value, now: DateTime<Utc>) -> Result<()> {
    let tasks = board.get("tasks").and_then(Value::as_array);
    if !tasks.into_iter().flatten().any(|t| task_id(t) == Some(new.task_id.as_str())) {
        return invalid("This task is no longer on the board.");
    }
    let session = Session {
        id: new_id(),
        task_id: new.task_id.clone(),
        start: parse_time(&new.start)?,
        end: Some(parse_time(&new.end)?),
        edited: true,
    };
    save(corrections, recorded, &session, now)
}

/// Corrects the start or the end of a session.
pub fn change(corrections: &mut Corrections, recorded: &[Stay], id: &str, changes: &WorkChanges, now: DateTime<Utc>) -> Result<()> {
    let mut session = find(corrections, recorded, id)?;
    if let Some(start) = &changes.start {
        session.start = parse_time(start)?;
    }
    if let Some(end) = &changes.end {
        session.end = Some(parse_time(end)?);
    }
    save(corrections, recorded, &session, now)
}

/// Removes a session. The history keeps it, if it was recorded.
pub fn delete(corrections: &mut Corrections, recorded: &[Stay], id: &str) -> Result<()> {
    let session = find(corrections, recorded, id)?;
    corrections.sessions.retain(|c| c.id != id);
    if recorded.iter().any(|stay| recorded_id(stay) == id) {
        corrections.sessions.push(correction(&session, true));
    }
    Ok(())
}

fn find(corrections: &Corrections, recorded: &[Stay], id: &str) -> Result<Session> {
    let found = sessions(recorded, corrections).into_iter().find(|s| s.id == id);
    found.ok_or_else(|| Refusal::NotFound("This worked time doesn't exist any more.".into()))
}

fn save(corrections: &mut Corrections, recorded: &[Stay], session: &Session, now: DateTime<Utc>) -> Result<()> {
    let end = session.end;
    if session.start > now || end.is_some_and(|end| end > now) {
        return invalid("Worked time can't be in the future.");
    }
    if end.is_some_and(|end| end <= session.start) {
        return invalid("The end must be after the start.");
    }
    let others = sessions(recorded, corrections);
    if others.iter().any(|s| s.id != session.id && s.task_id == session.task_id && overlap(s, session, now)) {
        return invalid("This task already has worked time then. Change that instead.");
    }
    corrections.sessions.retain(|c| c.id != session.id);
    corrections.sessions.push(correction(session, false));
    Ok(())
}

fn correction(session: &Session, removed: bool) -> Correction {
    Correction {
        id: session.id.clone(),
        task_id: session.task_id.clone(),
        start: timestamp(session.start),
        end: session.end.map(timestamp),
        removed,
        extra: Map::new(),
    }
}

fn parse_time(text: &str) -> Result<DateTime<Utc>> {
    crate::blocks::parse_time(text).map(|time| time.to_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(text: &str) -> DateTime<Utc> {
        parse_time(&format!("2026-01-05T{text}:00Z")).unwrap()
    }

    /// The parts of each task's sessions, such as "09:00-10:00/2".
    fn split(stays: &[(&str, &str, Option<&str>)]) -> Vec<(String, String)> {
        let stays: Vec<_> = stays
            .iter()
            .map(|(id, start, end)| Stay { task_id: (*id).into(), start: time(start), end: end.map(time) })
            .collect();
        let day = Span { start: time("00:00").into(), end: time("23:59").into() };
        let text = |p: &WorkPart| format!("{}-{}/{}", &p.start[11..16], &p.end[11..16], p.split_between);
        within(&stays, &Corrections::default(), &day, time("18:00"))
            .iter()
            .map(|s| (s.task_id.clone(), s.parts.iter().map(text).collect::<Vec<_>>().join(" ")))
            .collect()
    }

    fn expect(stays: &[(&str, &str, Option<&str>)], expected: &[(&str, &str)]) {
        let expected: Vec<_> = expected.iter().map(|(id, parts)| ((*id).to_owned(), (*parts).to_owned())).collect();
        assert_eq!(split(stays), expected);
    }

    #[test]
    fn overlaps_are_split_evenly() {
        expect(
            &[("a", "09:00", Some("12:00")), ("b", "10:00", Some("13:00")), ("c", "11:00", None)],
            &[
                ("a", "09:00-10:00/1 10:00-11:00/2 11:00-12:00/3"),
                ("b", "10:00-11:00/2 11:00-12:00/3 12:00-13:00/2"),
                ("c", "11:00-12:00/3 12:00-13:00/2 13:00-18:00/1"),
            ],
        );
        // The same time for both, and one right after the other.
        expect(&[("a", "09:00", Some("09:20")), ("b", "09:00", Some("09:20"))], &[("a", "09:00-09:20/2"), ("b", "09:00-09:20/2")]);
        expect(&[("a", "09:00", Some("10:00")), ("b", "10:00", Some("11:00"))], &[("a", "09:00-10:00/1"), ("b", "10:00-11:00/1")]);
    }

    #[test]
    fn a_long_task_pauses_for_a_short_one() {
        // Up to half an hour, or less than a quarter.
        expect(
            &[("long", "09:00", Some("14:00")), ("call", "10:00", Some("10:30")), ("errand", "11:00", Some("12:10")), ("other", "12:30", Some("14:00"))],
            &[
                ("long", "09:00-10:00/1 10:30-11:00/1 12:10-12:30/1 12:30-14:00/2"),
                ("call", "10:00-10:30/1"),
                ("errand", "11:00-12:10/1"),
                ("other", "12:30-14:00/2"),
            ],
        );
        // A short task that isn't within the long one is no interruption.
        expect(&[("a", "09:00", Some("12:00")), ("b", "11:50", Some("12:10"))], &[("a", "09:00-11:50/1 11:50-12:00/2"), ("b", "11:50-12:00/2 12:00-12:10/1")]);
        // Several long tasks pause, and an interruption can be interrupted.
        expect(
            &[("a", "09:00", Some("17:00")), ("b", "09:00", Some("17:00")), ("c", "10:00", Some("11:00")), ("d", "10:20", Some("10:30"))],
            &[
                ("a", "09:00-10:00/2 11:00-17:00/2"),
                ("b", "09:00-10:00/2 11:00-17:00/2"),
                ("c", "10:00-10:20/1 10:30-11:00/1"),
                ("d", "10:20-10:30/1"),
            ],
        );
    }
}
