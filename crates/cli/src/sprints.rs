//! The `tohdoh sprint` command group. The rules for sprints are in the server;
//! this only sends changes and prints the result.

use crate::display::{short_id, today};
use crate::parse_day;
use crate::resolve::resolve_prefix;
use crate::storage::Storage;
use anyhow::{Result, bail};
use clap::Subcommand;
use comfy_table::{Attribute, Cell, Color, Table};
use reqwest::Method;
use std::collections::BTreeMap;
use tohdohboard_types::{EndSprint, NewSprint, OpenSprint, PlanningData, SprintDecision, TaskIds, TohdohBoardData};

/// Subcommands of `tohdoh sprint`.
#[derive(Subcommand, Clone)]
pub enum SprintCommand {
    /// Show the current sprint and its tasks
    Show,
    /// Start a sprint (its length is in `tohdoh settings`)
    Start {
        /// First day (default: today)
        #[arg(long, value_parser = parse_day)]
        date: Option<String>,
        /// What the sprint is mainly about
        #[arg(long)]
        focus: Option<String>,
    },
    /// Put tasks into the current sprint
    Add {
        /// Task ids, or the beginnings of them
        #[arg(required = true)]
        task_ids: Vec<String>,
    },
    /// Take tasks out of the current sprint; they stay on the board
    Remove {
        /// Task ids, or the beginnings of them
        #[arg(required = true)]
        task_ids: Vec<String>,
    },
    /// End the current sprint
    ///
    /// Every unfinished task needs a decision: --carry, --backlog or --drop.
    /// Nothing changes if one is missing.
    End {
        /// Tasks to carry over into the next sprint (needs --next)
        #[arg(long, num_args = 1.., value_name = "TASK_ID", requires = "next")]
        carry: Vec<String>,
        /// Tasks to leave on the board, outside the next sprint
        #[arg(long, num_args = 1.., value_name = "TASK_ID")]
        backlog: Vec<String>,
        /// Tasks to give up; they move to the archive
        #[arg(long, num_args = 1.., value_name = "TASK_ID")]
        drop: Vec<String>,
        /// Notes from the review
        #[arg(long)]
        review: Option<String>,
        /// Start the next sprint on this day
        #[arg(long, value_name = "DATE", value_parser = parse_day)]
        next: Option<String>,
        /// What the next sprint is mainly about
        #[arg(long, requires = "next")]
        focus: Option<String>,
    },
}

/// Runs one sprint subcommand; `board` is used to resolve task ids.
///
/// # Errors
///
/// Fails on storage errors, if an id prefix is empty, unknown or ambiguous, if
/// there is no current sprint, or if the server turns the change down.
pub fn run(storage: &Storage, board: &TohdohBoardData, command: SprintCommand) -> Result<()> {
    let resolve = |prefixes: &[String]| -> Result<Vec<String>> {
        prefixes.iter().map(|p| resolve_prefix(&board.tasks, p)).collect()
    };
    let planning = storage.planning()?;
    let change = |path: &str, task_ids: &[String]| {
        let id = &current(&planning)?.sprint.id;
        let body = TaskIds { task_ids: resolve(task_ids)? };
        storage.change_planning(Method::POST, &format!("sprints/{id}/{path}"), &body)
    };
    match command {
        SprintCommand::Show => show(current(&planning)?, board),
        SprintCommand::Start { date, focus } => {
            let new = NewSprint {
                start_date: date.unwrap_or_else(today),
                focus: focus.unwrap_or_default(),
            };
            let planning = storage.change_planning(Method::POST, "sprints", &new)?;
            println!("Started a sprint: {}", summary(current(&planning)?));
        }
        SprintCommand::Add { task_ids } => {
            println!("{}", summary(current(&change("tasks", &task_ids)?)?));
        }
        SprintCommand::Remove { task_ids } => {
            println!("{}", summary(current(&change("tasks/remove", &task_ids)?)?));
        }
        SprintCommand::End { carry, backlog, drop, review, next, focus } => {
            let sprint = current(&planning)?;
            let mut decisions = BTreeMap::new();
            for (ids, decision) in [
                (carry, SprintDecision::CarryOver),
                (backlog, SprintDecision::Backlog),
                (drop, SprintDecision::Drop),
            ] {
                for id in resolve(&ids)? {
                    if let Some(earlier) = decisions.insert(id.clone(), decision)
                        && earlier != decision
                    {
                        bail!("Task {} has more than one decision.", short_id(&id));
                    }
                }
            }
            let end = EndSprint {
                decisions,
                review: review.unwrap_or_default(),
                next: next.map(|start_date| NewSprint { start_date, focus: focus.unwrap_or_default() }),
            };
            let path = format!("sprints/{}/end", sprint.sprint.id);
            let planning = storage.change_planning(Method::POST, &path, &end)?;
            println!("Sprint ended.");
            if let Some(next) = &planning.sprint {
                println!("Next sprint: {}", summary(next));
            }
        }
    }
    Ok(())
}

fn current(planning: &PlanningData) -> Result<&OpenSprint> {
    match &planning.sprint {
        Some(sprint) => Ok(sprint),
        None => bail!("No sprint is running. Start one with: tohdoh sprint start"),
    }
}

/// One line about a sprint.
fn summary(open: &OpenSprint) -> String {
    let sprint = &open.sprint;
    let focus = if sprint.focus.is_empty() { String::new() } else { format!("{}, ", sprint.focus) };
    let total = open.done_count + open.unfinished.len();
    format!("{focus}{} to {}, {} of {total} tasks done", sprint.start_date, sprint.end_date, open.done_count)
}

fn show(open: &OpenSprint, board: &TohdohBoardData) {
    println!("{}", summary(open));
    let mut table = Table::new();
    table.set_header(vec![
        Cell::new("ID").add_attribute(Attribute::Bold).fg(Color::Cyan),
        Cell::new("Title").add_attribute(Attribute::Bold),
        Cell::new("Context").add_attribute(Attribute::Bold).fg(Color::Green),
        Cell::new("Status").add_attribute(Attribute::Bold).fg(Color::Yellow),
        Cell::new("Due").add_attribute(Attribute::Bold).fg(Color::Magenta),
        Cell::new("Carried over").add_attribute(Attribute::Bold).fg(Color::DarkGrey),
    ]);
    // Archived tasks are only counted in the summary.
    let tasks = open.sprint.tasks.iter().filter_map(|t| board.tasks.iter().find(|b| b.id == t.task_id));
    for task in tasks {
        table.add_row(vec![
            short_id(&task.id),
            task.title.clone(),
            task.context_id.clone(),
            task.status.clone(),
            task.due_date.clone().unwrap_or_default(),
            open.carried.get(&task.id).map(|n| format!("{n}x")).unwrap_or_default(),
        ]);
    }
    println!("{table}");
}
