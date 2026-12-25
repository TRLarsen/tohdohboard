//! The `tohdoh goal` command group. The rules for goals are in the server;
//! this only sends changes and prints the result.

use crate::display::{short_id, today};
use crate::resolve::resolve_id;
use crate::storage::Storage;
use crate::{parse_day, parse_due};
use anyhow::Result;
use clap::{Args, Subcommand, ValueEnum};
use comfy_table::{Attribute, Cell, Color, Table};
use reqwest::Method;
use tohdohboard_types::{GoalChanges, GoalKind, GoalState, GoalStatus, NewProgress, PlanningData, ProgressBy};

/// Subcommands of `tohdoh goal`.
#[derive(Subcommand, Clone)]
pub enum GoalCommand {
    /// List visions and goals, smaller goals below the one they belong to
    List {
        /// Also show goals that are done or dropped
        #[arg(long)]
        all: bool,
    },
    /// Add a goal, a smaller goal (with --part-of) or a vision (with --vision)
    Add {
        /// Title; for a vision, the whole statement
        title: String,
        /// Add a vision: a direction for a year or more
        #[arg(long)]
        vision: bool,
        /// Further details
        #[command(flatten)]
        details: GoalDetails,
    },
    /// Change a goal
    ///
    /// Only the given fields change. `none` clears --part-of, --by and --count.
    Set {
        /// Goal id, or the beginning of it
        goal_id: String,
        /// New title
        #[arg(long)]
        title: Option<String>,
        /// Fields to change
        #[command(flatten)]
        details: GoalDetails,
    },
    /// Log progress on a goal: an amount, a note or both
    Log {
        /// Goal id, or the beginning of it
        goal_id: String,
        /// How much to add; negative to correct an earlier entry
        #[arg(long, allow_negative_numbers = true)]
        amount: Option<f64>,
        /// The day it happened (default: today)
        #[arg(long, value_parser = parse_day)]
        date: Option<String>,
        /// What was done
        note: Option<String>,
    },
    /// Delete a goal and its log
    Delete {
        /// Goal id, or the beginning of it
        goal_id: String,
    },
}

/// The optional fields of a goal.
#[derive(Args, Clone)]
pub struct GoalDetails {
    /// Id of the goal or vision it is part of, or the beginning of it
    #[arg(long)]
    part_of: Option<String>,
    /// How to tell that it is reached
    #[arg(long)]
    measure: Option<String>,
    /// Target date as YYYY-MM-DD
    #[arg(long, value_parser = parse_due)]
    by: Option<String>,
    /// Number to reach, for goals that are counted (such as 60)
    #[arg(long, value_parser = parse_count)]
    count: Option<Count>,
    /// What is counted (such as homes)
    #[arg(long)]
    unit: Option<String>,
    /// Where the goal stands
    #[arg(long)]
    state: Option<State>,
}

/// The number to reach; `None` clears it.
#[derive(Clone, Copy)]
struct Count(Option<f64>);

fn parse_count(s: &str) -> Result<Count, String> {
    match s {
        "none" => Ok(Count(None)),
        _ => s.parse().map(|n| Count(Some(n))).map_err(|_| format!("'{s}' is not a number (or `none`)")),
    }
}

/// [`GoalState`] as typed by the user.
#[derive(ValueEnum, Clone, Copy)]
enum State {
    Active,
    Later,
    Done,
    Dropped,
}

impl From<State> for GoalState {
    fn from(state: State) -> Self {
        match state {
            State::Active => Self::Active,
            State::Later => Self::Later,
            State::Done => Self::Done,
            State::Dropped => Self::Dropped,
        }
    }
}

impl GoalDetails {
    fn into_changes(self, planning: &PlanningData) -> Result<GoalChanges> {
        Ok(GoalChanges {
            parent_id: match self.part_of.as_deref() {
                None => None,
                Some("none") => Some(None),
                Some(prefix) => Some(Some(resolve_goal(planning, prefix)?)),
            },
            measure: self.measure,
            target_date: self.by.map(|d| Some(d).filter(|d| d != "none")),
            target: self.count.map(|c| c.0),
            unit: self.unit,
            state: self.state.map(Into::into),
            ..Default::default()
        })
    }
}

/// Resolves the beginning of an id to one goal or vision.
///
/// # Errors
///
/// See [`resolve_id`].
pub fn resolve_goal(planning: &PlanningData, prefix: &str) -> Result<String> {
    let goals = planning.goals.iter().map(|g| (g.goal.id.as_str(), g.goal.title.as_str()));
    resolve_id("Goal", goals, prefix)
}

/// Runs one goal subcommand.
///
/// # Errors
///
/// Fails on storage errors, if an id prefix is empty, unknown or ambiguous, or
/// if the server turns the change down.
pub fn run(storage: &Storage, command: GoalCommand) -> Result<()> {
    let planning = storage.planning()?;
    match command {
        GoalCommand::List { all } => {
            println!("{}", table(&planning, all));
            warn_over_cap(&planning);
        }
        GoalCommand::Add { title, vision, details } => {
            let changes = GoalChanges {
                kind: Some(if vision { GoalKind::Vision } else { GoalKind::Goal }),
                title: Some(title.clone()),
                ..details.into_changes(&planning)?
            };
            let planning = storage.change_planning(Method::POST, "goals", &changes)?;
            println!("Added: {title}");
            warn_over_cap(&planning);
        }
        GoalCommand::Set { goal_id, title, details } => {
            let id = resolve_goal(&planning, &goal_id)?;
            let changes = GoalChanges { title, ..details.into_changes(&planning)? };
            let planning = storage.change_planning(Method::PATCH, &format!("goals/{id}"), &changes)?;
            println!("Changed goal.");
            warn_over_cap(&planning);
        }
        GoalCommand::Log { goal_id, amount, date, note } => {
            let id = resolve_goal(&planning, &goal_id)?;
            let entry = NewProgress {
                date: date.unwrap_or_else(today),
                amount,
                note: note.unwrap_or_default(),
            };
            let planning = storage.change_planning(Method::POST, &format!("goals/{id}/log"), &entry)?;
            let goal = planning.goals.iter().find(|g| g.goal.id == id);
            println!("Logged. {}", goal.map(progress_text).unwrap_or_default());
        }
        GoalCommand::Delete { goal_id } => {
            let id = resolve_goal(&planning, &goal_id)?;
            storage.change_planning(Method::DELETE, &format!("goals/{id}"), &())?;
            println!("Goal deleted.");
        }
    }
    Ok(())
}

fn warn_over_cap(planning: &PlanningData) {
    if planning.over_goal_cap {
        println!(
            "You have more than {} active goals. Consider setting one aside: tohdoh goal set <GOAL_ID> --state later",
            planning.settings.goal_cap
        );
    }
}

fn table(planning: &PlanningData, all: bool) -> Table {
    let mut table = Table::new();
    table.set_header(vec![
        Cell::new("ID").add_attribute(Attribute::Bold).fg(Color::Cyan),
        Cell::new("Goal").add_attribute(Attribute::Bold),
        Cell::new("State").add_attribute(Attribute::Bold).fg(Color::Yellow),
        Cell::new("Progress").add_attribute(Attribute::Bold).fg(Color::Green),
        Cell::new("By").add_attribute(Attribute::Bold).fg(Color::Magenta),
    ]);
    for (goal, depth) in in_tree_order(&planning.goals, all) {
        let mark = if goal.goal.kind == GoalKind::Vision { "Vision: " } else { "" };
        table.add_row(vec![
            short_id(&goal.goal.id),
            format!("{}{mark}{}", "  ".repeat(depth), goal.goal.title),
            format!("{:?}", goal.goal.state).to_lowercase(),
            progress_text(goal),
            goal.goal.target_date.clone().unwrap_or_default(),
        ]);
    }
    table
}

/// Each shown goal with its depth, smaller goals right after the one they are
/// part of. A goal whose parent isn't shown is at the top.
pub fn in_tree_order(goals: &[GoalStatus], all: bool) -> Vec<(&GoalStatus, usize)> {
    fn add<'a>(shown: &[&'a GoalStatus], goal: &'a GoalStatus, depth: usize, out: &mut Vec<(&'a GoalStatus, usize)>) {
        out.push((goal, depth));
        for part in shown.iter().filter(|g| g.goal.parent_id.as_ref() == Some(&goal.goal.id)) {
            add(shown, part, depth + 1, out);
        }
    }
    let is_open = |g: &&GoalStatus| all || matches!(g.goal.state, GoalState::Active | GoalState::Later);
    let shown: Vec<_> = goals.iter().filter(is_open).collect();
    let mut out = Vec::new();
    for goal in &shown {
        if !shown.iter().any(|g| Some(&g.goal.id) == goal.goal.parent_id.as_ref()) {
            add(&shown, goal, 0, &mut out);
        }
    }
    out
}

/// Progress in words, such as `14 of 60 homes`; empty if there is nothing to
/// count yet.
fn progress_text(goal: &GoalStatus) -> String {
    let Some(progress) = goal.progress.as_ref().filter(|p| p.total != 0.0) else {
        return String::new();
    };
    let what = match progress.by {
        ProgressBy::Count => &goal.goal.unit,
        ProgressBy::Goals => "smaller goals",
        ProgressBy::Tasks => "tasks",
    };
    let round = |n: f64| (n * 100.0).round() / 100.0;
    format!("{} of {} {what}", round(progress.done), round(progress.total)).trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn goal(id: &str, parent: Option<&str>, state: &str) -> GoalStatus {
        serde_json::from_value(json!({
            "id": id, "title": id, "parentId": parent, "state": state, "createdAt": "", "updatedAt": ""
        }))
        .unwrap()
    }

    #[test]
    fn smaller_goals_follow_their_goal() {
        let goals = [
            goal("a2", Some("a"), "active"),
            goal("b", None, "later"),
            goal("a", None, "active"),
            goal("done", None, "done"),
            goal("d1", Some("done"), "active"),
            goal("a21", Some("a2"), "active"),
        ];
        let order = |all| {
            let list = in_tree_order(&goals, all);
            list.iter().map(|(g, depth)| format!("{}{}", g.goal.id, depth)).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(order(false), "b0 a0 a21 a212 d10");
        assert_eq!(order(true), "b0 a0 a21 a212 done0 d11");
    }

    #[test]
    fn progress_in_words() {
        let mut g = goal("a", None, "active");
        g.goal.unit = "homes".into();
        assert_eq!(progress_text(&g), "");
        g.progress = serde_json::from_value(json!({ "by": "count", "done": 14.5, "total": 60 })).unwrap();
        assert_eq!(progress_text(&g), "14.5 of 60 homes");
        g.progress = serde_json::from_value(json!({ "by": "tasks", "done": 0, "total": 0 })).unwrap();
        assert_eq!(progress_text(&g), "");
    }
}
