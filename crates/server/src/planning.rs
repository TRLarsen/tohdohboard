//! Goals and sprints: the rules, as functions over [`Planning`].
//!
//! Nothing here does I/O; the routes load and save the files around it. The
//! current time is a parameter. Calendar days come from the client, because
//! the server can't know which time zone the user is in.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use chrono::{DateTime, Days, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tohdohboard_types::{
    EndSprint, Goal, GoalChanges, GoalKind, GoalState, GoalStatus, NewProgress, NewSprint,
    OpenSprint, PlanningData, PlanningSettings, Progress, ProgressBy, ProgressEntry,
    SettingsChanges, Sprint, SprintChanges, SprintDecision, SprintOutcome, SprintTask,
};
use uuid::Uuid;

use crate::archive::{task_id, timestamp};

/// The version of the `planning.json` format that this server writes.
pub const FORMAT_VERSION: u32 = 1;

/// The document stored in `planning.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Planning {
    /// See [`FORMAT_VERSION`].
    pub format_version: u32,
    /// Planning preferences.
    #[serde(default)]
    pub settings: PlanningSettings,
    /// Visions and goals, in the order they were created.
    #[serde(default)]
    pub goals: Vec<Goal>,
    /// Sprints, oldest first. Only the last one can be open.
    #[serde(default)]
    pub sprints: Vec<Sprint>,
    /// Fields this version does not know about, kept verbatim.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Planning {
    fn default() -> Self {
        Self {
            format_version: FORMAT_VERSION,
            settings: PlanningSettings::default(),
            goals: Vec::new(),
            sprints: Vec::new(),
            extra: Map::new(),
        }
    }
}

/// Why a request was turned down. The text is meant for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The goal, log entry, sprint or time block does not exist.
    NotFound(String),
    /// The request breaks a rule.
    Invalid(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(text) | Self::Invalid(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for Refusal {}

type Result<T> = std::result::Result<T, Refusal>;

fn invalid<T>(text: impl Into<String>) -> Result<T> {
    Err(Refusal::Invalid(text.into()))
}

/// What planning needs to know about the tasks on the board and in the archive.
#[derive(Debug, Default)]
pub struct Tasks {
    on_board: HashSet<String>,
    finished: HashSet<String>,
    /// Finished and total number of tasks, by goal id.
    by_goal: HashMap<String, (u32, u32)>,
}

impl Tasks {
    /// Looks at all tasks. `done_column` is the id of the column of finished
    /// tasks. Tasks archived from any other column were given up, so they don't
    /// count towards their goal.
    pub fn new(board: &Value, archive: &[Value], done_column: &str) -> Self {
        let mut tasks = Self::default();
        let on_board = board.get("tasks").and_then(Value::as_array);
        let on_board = on_board.into_iter().flatten().map(|t| (t, true));
        for (task, is_on_board) in on_board.chain(archive.iter().map(|t| (t, false))) {
            let Some(id) = task_id(task) else { continue };
            let finished = task.get("status").and_then(Value::as_str) == Some(done_column);
            if is_on_board {
                tasks.on_board.insert(id.to_owned());
            }
            if finished {
                tasks.finished.insert(id.to_owned());
            }
            if let Some(goal) = task.get("goalId").and_then(Value::as_str)
                && (finished || is_on_board)
            {
                let count = tasks.by_goal.entry(goal.to_owned()).or_default();
                count.0 += u32::from(finished);
                count.1 += 1;
            }
        }
        tasks
    }

    fn is_unfinished(&self, id: &str) -> bool {
        self.on_board.contains(id) && !self.finished.contains(id)
    }
}

/// Everything clients show about goals and sprints.
pub fn overview(planning: &Planning, tasks: &Tasks) -> PlanningData {
    let mut goals: Vec<_> = planning
        .goals
        .iter()
        .map(|goal| GoalStatus {
            goal: goal.clone(),
            progress: progress(planning, goal, tasks),
        })
        .collect();
    // Stable, so goals without a date stay in the order they were created.
    goals.sort_by_key(|g| (g.goal.target_date.is_none(), g.goal.target_date.clone()));

    let active = planning
        .goals
        .iter()
        .filter(|g| g.state == GoalState::Active && is_top_level(planning, g))
        .count();

    let mut past_sprints = planning.sprints.clone();
    past_sprints.retain(|s| s.ended_at.is_some());
    past_sprints.reverse();

    PlanningData {
        settings: planning.settings.clone(),
        goals,
        sprint: planning
            .sprints
            .iter()
            .find(|s| s.ended_at.is_none())
            .map(|s| open_sprint(planning, s, tasks)),
        past_sprints,
        over_goal_cap: active > planning.settings.goal_cap as usize,
    }
}

/// Whether this is a goal that isn't part of another goal. Only these count
/// towards the cap.
fn is_top_level(planning: &Planning, goal: &Goal) -> bool {
    let parent = goal.parent_id.as_deref().and_then(|id| find(planning, id));
    goal.kind == GoalKind::Goal && parent.is_none_or(|p| p.kind == GoalKind::Vision)
}

fn find<'a>(planning: &'a Planning, id: &str) -> Option<&'a Goal> {
    planning.goals.iter().find(|g| g.id == id)
}

/// A goal with a `target` is measured by its log, one with smaller goals by
/// those, and any other by its tasks.
fn progress(planning: &Planning, goal: &Goal, tasks: &Tasks) -> Option<Progress> {
    if goal.kind == GoalKind::Vision {
        return None;
    }
    if let Some(total) = goal.target {
        let done = goal.log.iter().filter_map(|e| e.amount).sum();
        return Some(Progress { by: ProgressBy::Count, done, total });
    }
    let parts: Vec<_> = planning
        .goals
        .iter()
        .filter(|g| g.parent_id.as_ref() == Some(&goal.id) && g.state != GoalState::Dropped)
        .collect();
    if !parts.is_empty() {
        let done = parts.iter().filter(|g| g.state == GoalState::Done).count();
        return Some(Progress { by: ProgressBy::Goals, done: done as f64, total: parts.len() as f64 });
    }
    let (done, total) = tasks.by_goal.get(&goal.id).copied().unwrap_or_default();
    Some(Progress { by: ProgressBy::Tasks, done: done.into(), total: total.into() })
}

fn open_sprint(planning: &Planning, sprint: &Sprint, tasks: &Tasks) -> OpenSprint {
    let ids = || sprint.tasks.iter().map(|t| &t.task_id);
    let mut carried = BTreeMap::new();
    for past in planning.sprints.iter().flat_map(|s| &s.tasks) {
        if past.outcome == Some(SprintOutcome::CarriedOver) && ids().any(|id| *id == past.task_id) {
            *carried.entry(past.task_id.clone()).or_insert(0) += 1;
        }
    }
    OpenSprint {
        done_count: ids().filter(|id| tasks.finished.contains(*id)).count(),
        unfinished: ids().filter(|id| tasks.is_unfinished(id)).cloned().collect(),
        carried,
        sprint: sprint.clone(),
    }
}

/// Creates a vision or goal.
pub fn add_goal(planning: &mut Planning, changes: GoalChanges, now: DateTime<Utc>) -> Result<()> {
    if changes.title.is_none() {
        return invalid("A goal needs a title.");
    }
    let mut goal = Goal {
        id: new_id(),
        kind: changes.kind.unwrap_or_default(),
        title: String::new(),
        measure: String::new(),
        parent_id: None,
        state: GoalState::Active,
        target_date: None,
        target: None,
        unit: String::new(),
        log: Vec::new(),
        created_at: timestamp(now),
        updated_at: timestamp(now),
        closed_at: None,
        extra: Map::new(),
    };
    apply(planning, &mut goal, GoalChanges { kind: None, ..changes }, now)?;
    planning.goals.push(goal);
    Ok(())
}

/// Changes the given fields of a goal.
pub fn change_goal(
    planning: &mut Planning,
    id: &str,
    changes: GoalChanges,
    now: DateTime<Utc>,
) -> Result<()> {
    let mut goal = goal_mut(planning, id)?.clone();
    apply(planning, &mut goal, changes, now)?;
    *goal_mut(planning, id)? = goal;
    Ok(())
}

fn apply(
    planning: &Planning,
    goal: &mut Goal,
    changes: GoalChanges,
    now: DateTime<Utc>,
) -> Result<()> {
    if changes.kind.is_some_and(|kind| kind != goal.kind) {
        return invalid("A vision can't be turned into a goal, or a goal into a vision.");
    }
    if let Some(title) = changes.title {
        goal.title = title.trim().to_owned();
        if goal.title.is_empty() {
            return invalid("A goal needs a title.");
        }
    }
    if let Some(measure) = changes.measure {
        goal.measure = measure;
    }
    if let Some(parent) = changes.parent_id {
        if let Some(parent) = &parent {
            check_parent(planning, goal, parent)?;
        }
        goal.parent_id = parent;
    }
    if let Some(date) = changes.target_date {
        if let Some(date) = &date {
            parse_date(date)?;
        }
        goal.target_date = date;
    }
    if let Some(target) = changes.target {
        if target.is_some() && goal.kind == GoalKind::Vision {
            return invalid("A vision has no number to reach. Add a goal for it instead.");
        }
        if target.is_some_and(|t| t <= 0.0) {
            return invalid("The number to reach must be more than 0.");
        }
        goal.target = target;
    }
    if let Some(unit) = changes.unit {
        goal.unit = unit.trim().to_owned();
    }
    if let Some(state) = changes.state
        && state != goal.state
    {
        goal.state = state;
        let closed = matches!(state, GoalState::Done | GoalState::Dropped);
        goal.closed_at = closed.then(|| timestamp(now));
    }
    goal.updated_at = timestamp(now);
    Ok(())
}

fn check_parent(planning: &Planning, goal: &Goal, parent: &str) -> Result<()> {
    if goal.kind == GoalKind::Vision {
        return invalid("A vision can't be part of a goal or another vision.");
    }
    let Some(parent) = find(planning, parent) else {
        return invalid("The goal or vision that this should be part of doesn't exist.");
    };
    // Walk up from the new parent. Loops can't exist yet, but a hand-edited
    // file must not make this run forever.
    let mut above = Some(parent);
    for _ in 0..=planning.goals.len() {
        let Some(g) = above else { return Ok(()) };
        if g.id == goal.id {
            break;
        }
        above = g.parent_id.as_deref().and_then(|id| find(planning, id));
    }
    invalid("A goal can't be part of itself or of one of its smaller goals.")
}

/// Deletes a goal and its log. Tasks keep their `goalId`, which then points
/// nowhere. Goals under a deleted vision stay, without a vision.
pub fn delete_goal(planning: &mut Planning, id: &str) -> Result<()> {
    let kind = goal_mut(planning, id)?.kind;
    let is_part = |g: &Goal| g.parent_id.as_deref() == Some(id);
    if kind == GoalKind::Goal && planning.goals.iter().any(is_part) {
        return invalid("This goal has smaller goals. Delete or move them first.");
    }
    planning.goals.retain(|g| g.id != id);
    for goal in planning.goals.iter_mut().filter(|g| is_part(g)) {
        goal.parent_id = None;
    }
    Ok(())
}

/// Adds an entry to a goal's progress log.
pub fn log_progress(
    planning: &mut Planning,
    id: &str,
    new: NewProgress,
    now: DateTime<Utc>,
) -> Result<()> {
    let goal = goal_mut(planning, id)?;
    if goal.kind == GoalKind::Vision {
        return invalid("Progress is logged on goals, not on visions.");
    }
    parse_date(&new.date)?;
    let note = new.note.trim().to_owned();
    if new.amount.unwrap_or(0.0) == 0.0 && note.is_empty() {
        return invalid("Give an amount or a note.");
    }
    goal.log.push(ProgressEntry {
        id: new_id(),
        date: new.date,
        amount: new.amount,
        note,
        extra: Map::new(),
    });
    goal.log.sort_by(|a, b| a.date.cmp(&b.date));
    goal.updated_at = timestamp(now);
    Ok(())
}

/// Removes an entry from a goal's progress log.
pub fn delete_progress(
    planning: &mut Planning,
    id: &str,
    entry: &str,
    now: DateTime<Utc>,
) -> Result<()> {
    let goal = goal_mut(planning, id)?;
    let before = goal.log.len();
    goal.log.retain(|e| e.id != entry);
    if goal.log.len() == before {
        return Err(Refusal::NotFound("This log entry doesn't exist.".into()));
    }
    goal.updated_at = timestamp(now);
    Ok(())
}

/// Starts a sprint of the length in the settings.
pub fn start_sprint(planning: &mut Planning, new: NewSprint) -> Result<()> {
    if planning.sprints.iter().any(|s| s.ended_at.is_none()) {
        return invalid("There is already a sprint. End it before starting another one.");
    }
    let start = parse_date(&new.start_date)?;
    let days = planning.settings.sprint_days.max(1);
    let Some(end) = start.checked_add_days(Days::new(u64::from(days) - 1)) else {
        return invalid("The sprint starts too far in the future.");
    };
    planning.sprints.push(Sprint {
        id: new_id(),
        start_date: new.start_date,
        end_date: end.to_string(),
        focus: new.focus.trim().to_owned(),
        tasks: Vec::new(),
        review: String::new(),
        ended_at: None,
        extra: Map::new(),
    });
    Ok(())
}

/// Changes the dates or the focus of the open sprint.
pub fn change_sprint(planning: &mut Planning, id: &str, changes: SprintChanges) -> Result<()> {
    let sprint = open_sprint_mut(planning, id)?;
    let start = changes.start_date.unwrap_or_else(|| sprint.start_date.clone());
    let end = changes.end_date.unwrap_or_else(|| sprint.end_date.clone());
    if parse_date(&end)? < parse_date(&start)? {
        return invalid("The sprint can't end before it starts.");
    }
    sprint.start_date = start;
    sprint.end_date = end;
    if let Some(focus) = changes.focus {
        sprint.focus = focus.trim().to_owned();
    }
    Ok(())
}

/// Puts tasks into the open sprint. Tasks that aren't on the board or already
/// in the sprint are ignored.
pub fn add_to_sprint(
    planning: &mut Planning,
    id: &str,
    ids: &[String],
    tasks: &Tasks,
    now: DateTime<Utc>,
) -> Result<()> {
    let sprint = open_sprint_mut(planning, id)?;
    for id in ids {
        if tasks.on_board.contains(id) && !sprint.tasks.iter().any(|t| t.task_id == *id) {
            sprint.tasks.push(sprint_task(id, now));
        }
    }
    Ok(())
}

/// Puts the next card of a repeating task into the open sprint, if the card
/// before it was in this or an earlier one. Returns whether it did.
pub fn follow_in_sprint(planning: &mut Planning, old_task: &str, new_task: &str, now: DateTime<Utc>) -> bool {
    let has = |sprint: &Sprint, id| sprint.tasks.iter().any(|t| t.task_id == id);
    let was_planned = planning.sprints.iter().any(|s| has(s, old_task));
    let open = planning.sprints.iter_mut().find(|s| s.ended_at.is_none() && !has(s, new_task));
    let Some(sprint) = open.filter(|_| was_planned) else { return false };
    sprint.tasks.push(sprint_task(new_task, now));
    true
}

/// Takes tasks out of the open sprint. They stay on the board.
pub fn remove_from_sprint(planning: &mut Planning, id: &str, ids: &[String]) -> Result<()> {
    open_sprint_mut(planning, id)?
        .tasks
        .retain(|t| !ids.contains(&t.task_id));
    Ok(())
}

/// Ends the open sprint, records what became of each task, and starts the next
/// sprint if asked to. Returns the ids of the tasks to archive.
///
/// Every unfinished task needs a decision. Decisions about any other task are
/// ignored, because it may have been finished or removed in the meantime.
pub fn end_sprint(
    planning: &mut Planning,
    id: &str,
    end: EndSprint,
    tasks: &Tasks,
    now: DateTime<Utc>,
) -> Result<Vec<String>> {
    let sprint = open_sprint_mut(planning, id)?;
    let mut carry_over = Vec::new();
    let mut dropped = Vec::new();
    let mut undecided = 0;
    for task in &mut sprint.tasks {
        let id = &task.task_id;
        task.outcome = Some(if tasks.finished.contains(id) {
            SprintOutcome::Done
        } else if !tasks.on_board.contains(id) {
            SprintOutcome::Dropped
        } else {
            match end.decisions.get(id) {
                Some(SprintDecision::CarryOver) => {
                    carry_over.push(id.clone());
                    SprintOutcome::CarriedOver
                }
                Some(SprintDecision::Backlog) => SprintOutcome::Backlog,
                Some(SprintDecision::Drop) => {
                    dropped.push(id.clone());
                    SprintOutcome::Dropped
                }
                None => {
                    undecided += 1;
                    continue;
                }
            }
        });
    }
    if undecided > 0 {
        return invalid(format!(
            "Decide what to do with every unfinished task first ({undecided} left)."
        ));
    }
    if !carry_over.is_empty() && end.next.is_none() {
        return invalid("Tasks can only be carried over if the next sprint starts now.");
    }
    sprint.review = end.review.trim().to_owned();
    sprint.ended_at = Some(timestamp(now));
    if let Some(next) = end.next {
        start_sprint(planning, next)?;
        let next = planning.sprints.last_mut().expect("just started");
        next.tasks = carry_over.iter().map(|id| sprint_task(id, now)).collect();
    }
    Ok(dropped)
}

/// Changes the given settings.
pub fn change_settings(planning: &mut Planning, changes: SettingsChanges) -> Result<()> {
    if let Some(cap) = changes.goal_cap {
        if cap == 0 {
            return invalid("The number of goals must be at least 1.");
        }
        planning.settings.goal_cap = cap;
    }
    if let Some(days) = changes.sprint_days {
        if !(1..=90).contains(&days) {
            return invalid("A sprint must last between 1 and 90 days.");
        }
        planning.settings.sprint_days = days;
    }
    if let Some(hours) = changes.day_hours {
        if !(1..=24).contains(&hours) {
            return invalid("The hours to plan in a day must be between 1 and 24.");
        }
        planning.settings.day_hours = hours;
    }
    if let Some(column) = changes.work_column {
        if column.trim().is_empty() {
            return invalid("Choose the column whose tasks you are working on.");
        }
        planning.settings.work_column = column;
    }
    Ok(())
}

fn goal_mut<'a>(planning: &'a mut Planning, id: &str) -> Result<&'a mut Goal> {
    let goal = planning.goals.iter_mut().find(|g| g.id == id);
    goal.ok_or_else(|| Refusal::NotFound("This goal doesn't exist.".into()))
}

fn open_sprint_mut<'a>(planning: &'a mut Planning, id: &str) -> Result<&'a mut Sprint> {
    let sprint = planning.sprints.iter_mut().find(|s| s.id == id);
    let sprint = sprint.ok_or_else(|| Refusal::NotFound("This sprint doesn't exist.".into()))?;
    if sprint.ended_at.is_some() {
        return invalid("This sprint has already ended.");
    }
    Ok(sprint)
}

fn sprint_task(id: &str, now: DateTime<Utc>) -> SprintTask {
    SprintTask {
        task_id: id.to_owned(),
        added_at: timestamp(now),
        outcome: None,
        extra: Map::new(),
    }
}

pub(crate) fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Parses `YYYY-MM-DD`, and nothing looser: clients compare dates as text.
pub(crate) fn parse_date(text: &str) -> Result<NaiveDate> {
    match NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        Ok(date) if date.to_string() == text => Ok(date),
        _ => invalid(format!("'{text}' is not a date in the form YYYY-MM-DD.")),
    }
}
