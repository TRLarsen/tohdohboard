//! `tohdoh`: a terminal task manager for TohdohBoard.
//!
//! TohdohBoard is a kanban-style board: **tasks** live in **contexts**
//! (swimlanes such as `work`) and **columns** (statuses such as `todo`,
//! `doing`, `done`). This crate is the command-line client; it reads and
//! writes the same JSON document as the web app and the backend.
//!
//! # Where the data lives
//!
//! On the server. Set `TOHDOH_URL` to the server's `/api/data` URL; every
//! command reads and writes the board over HTTP (archive commands use the
//! `/api/archive` endpoints, derived from that URL). See [`storage`] for
//! details.
//!
//! # Usage
//!
//! Contexts and columns are always referred to by their **id** (`todo`), never
//! by display name (`To Do`).
//!
//! ```text
//! export TOHDOH_URL="http://localhost:3001/api/data"
//!
//! tohdoh add "Write report" --context work --status todo "First draft"
//! tohdoh tui                           # full-screen app
//! tohdoh list --context work
//! tohdoh move 1a2b3c4d --status doing
//! tohdoh add "Pay rent" --context work --due 2026-12-01
//! tohdoh due 1a2b3c4d 2026-12-05       # or `none` to clear
//! tohdoh goal add "Submit a paper" --by 2027-02-26
//! tohdoh link 1a2b3c4d 5e6f7a8b        # task, goal
//! tohdoh sprint start --focus "First draft"
//! tohdoh sprint add 1a2b3c4d
//! tohdoh delete 1a2b3c4d
//! tohdoh archive done                  # archive everything in the done column
//! tohdoh archive list
//! tohdoh archive restore 1a2b3c4d
//! tohdoh add-context "Side Projects"   # id: side-projects
//! tohdoh add-column "In Review"        # id: in-review
//! ```
//!
//! Run `tohdoh --help` or `tohdoh <command> --help` for the options.
//!
//! # Code layout
//!
//! * [`tohdohboard_types`]: the types of the board document, shared with the server.
//! * [`display`]: timestamps and positions.
//! * [`storage`]: loading and saving it, plus the archive, on the server.
//! * [`resolve`]: turning an id prefix into exactly one task.
//! * [`archive`]: the `tohdoh archive` command group.
//! * [`goals`] and [`sprints`]: the `tohdoh goal` and `tohdoh sprint` command groups.
//! * [`tui`]: the full-screen app, `tohdoh tui`.
//! * this module: the [`clap`] command-line definition and the command
//!   implementations, all in [`run`].

#![warn(missing_docs)]

mod archive;
mod display;
mod goals;
mod resolve;
mod sprints;
mod storage;
#[cfg(test)]
mod test_server;
mod tui;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use display::{now, position_of, short_time};
use resolve::resolve_prefix;
use storage::{BoardChanged, Storage};
use reqwest::Method;
use tohdohboard_types::{Column, Context, SettingsChanges, Task};
use uuid::Uuid;
use comfy_table::{Table, Color, Cell, Attribute};

/// Command-line interface of `tohdoh`.
///
/// The about text shown by `--help` is set explicitly on the `command`
/// attribute below.
#[derive(Parser)]
#[command(name = "tohdoh")]
#[command(about = "A native Rust terminal task manager for TohdohBoard", long_about = None)]
struct Cli {
    /// The subcommand to run.
    #[command(subcommand)]
    command: Commands,
}

/// The `tohdoh` subcommands.
///
/// Each variant doubles as the `--help` text of its subcommand: the first line
/// is the summary, the rest appears in `tohdoh <command> --help`.
#[derive(Subcommand, Clone)]
enum Commands {
    /// Open the board as a full-screen app
    ///
    /// Shows and changes the board, and shows the planned and worked time of a
    /// day. Press `?` in it for the keys.
    Tui,
    /// Add a task
    ///
    /// Create a task in the given context.
    ///
    /// The context and status must already exist (see `add-context` and
    /// `add-column`); the status defaults to `todo`. The task gets a fresh random
    /// id; use `list` to see its first 8 characters.
    Add {
        /// Task title
        title: String,
        /// Context id the task belongs to (e.g. `work`)
        #[arg(long)]
        context: String,
        /// Column id to put the task in (e.g. `todo`, `doing`, `done`)
        #[arg(long, default_value = "todo")]
        status: String,
        /// Due date as YYYY-MM-DD (optional)
        #[arg(long, value_parser = parse_due)]
        due: Option<String>,
        /// Planned start date as YYYY-MM-DD (optional)
        #[arg(long, value_parser = parse_due)]
        start: Option<String>,
        /// Id of the goal it works towards, or the beginning of it (optional)
        #[arg(long)]
        goal: Option<String>,
        /// Longer description (optional; stored empty if omitted)
        description: Option<String>,
    },
    /// List tasks
    ///
    /// Prints a table of tasks (id prefix, title, context, status, due date,
    /// last update),
    /// sorted by context position and then column position. Tasks whose context
    /// or column is unknown count as position 0. Both filters take ids and may be combined.
    List {
        /// Only show tasks in this context id
        #[arg(long)]
        context: Option<String>,
        /// Only show tasks in this column id
        #[arg(long)]
        status: Option<String>,
    },
    /// Move a task
    ///
    /// Change the status and/or context of a task.
    ///
    /// TASK_ID is matched as a case-insensitive prefix of the full id and must identify exactly
    /// one task (an empty or ambiguous prefix is an error). With
    /// neither `--status` nor `--context` the task is left as is, except that its
    /// updated time is refreshed.
    Move {
        /// Task id, or the beginning of it (the first 8 characters shown by `list` suffice)
        task_id: String,
        /// Column id to move the task to
        #[arg(long)]
        status: Option<String>,
        /// Context id to move the task to
        #[arg(long)]
        context: Option<String>,
    },
    /// Delete a task
    ///
    /// Delete the task whose id starts with TASK_ID.
    ///
    /// TASK_ID must identify exactly one task: an empty prefix, or one matching
    /// several tasks, is an error that lists the candidates.
    Delete {
        /// Task id, or the beginning of it (the first 8 characters shown by `list` suffice)
        task_id: String,
    },
    /// Set or clear a task's due date
    ///
    /// DATE is `YYYY-MM-DD`, or `none` to remove the due date. TASK_ID must
    /// identify exactly one task.
    Due {
        /// Task id, or the beginning of it
        task_id: String,
        /// Due date (YYYY-MM-DD) or `none`
        #[arg(value_parser = parse_due)]
        date: String,
    },
    /// Set or clear a task's planned start date
    ///
    /// DATE is `YYYY-MM-DD`, or `none` to remove the start date. TASK_ID must
    /// identify exactly one task.
    Start {
        /// Task id, or the beginning of it
        task_id: String,
        /// Start date (YYYY-MM-DD) or `none`
        #[arg(value_parser = parse_due)]
        date: String,
    },
    /// Link a task to a goal, or unlink it
    Link {
        /// Task id, or the beginning of it
        task_id: String,
        /// Goal id, or the beginning of it (see `goal list`), or `none`
        goal_id: String,
    },
    /// List and change goals and visions
    Goal {
        /// What to do
        #[command(subcommand)]
        command: goals::GoalCommand,
    },
    /// Plan, show and end sprints
    Sprint {
        /// What to do
        #[command(subcommand)]
        command: sprints::SprintCommand,
    },
    /// Show or change the goal cap, the sprint length and the hours to plan in a day
    Settings {
        /// How many goals to have active at once (going over it only warns)
        #[arg(long)]
        goal_cap: Option<u32>,
        /// Length of new sprints in days
        #[arg(long)]
        sprint_days: Option<u32>,
        /// How many hours to plan in a day at most (going over it only warns)
        #[arg(long)]
        day_hours: Option<u32>,
    },
    /// Add a context (swimlane)
    ///
    /// The id is the name lowercased, trimmed, with spaces replaced by `-`
    /// (`"Side Projects"` becomes `side-projects`); the name is stored as typed.
    /// Fails if a context with that id already exists. The new context is placed
    /// at position `count + 1`.
    AddContext {
        /// Display name; the id is derived from it
        name: String,
    },
    /// Add a column (status)
    ///
    /// The id is the name lowercased, trimmed, with spaces replaced by `-`
    /// (`"In Review"` becomes `in-review`); the name is stored as typed. Fails if
    /// a column with that id already exists. The new column is placed at position
    /// `count + 1`.
    AddColumn {
        /// Display name; the id is derived from it
        name: String,
    },
    /// Archive finished tasks, list or restore archived ones
    ///
    /// Archived tasks are kept out of the board but not deleted. Old done tasks
    /// are archived automatically by the server (see its config.toml); these
    /// commands archive on demand.
    Archive {
        /// What to do with the archive
        #[command(subcommand)]
        command: archive::ArchiveCommand,
    },
}

/// Like [`parse_due`], for dates that can't be cleared.
fn parse_day(s: &str) -> Result<String, String> {
    match parse_due(s)?.as_str() {
        "none" => Err("expected a date as YYYY-MM-DD".into()),
        day => Ok(day.into()),
    }
}

/// Checks a due date typed by the user: a real calendar date as `YYYY-MM-DD`
/// (kept as typed), or `none` (any case, returned as `none`). Used by every
/// command that takes a date; dates already stored on tasks are never validated.
fn parse_due(s: &str) -> Result<String, String> {
    if s.eq_ignore_ascii_case("none") {
        return Ok("none".into());
    }
    match chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        Ok(d) if d.to_string() == s => Ok(s.into()),
        _ => Err(format!("'{s}' is not a valid date, expected YYYY-MM-DD (or `none`)")),
    }
}

/// How often a command is tried when the board keeps changing while it runs.
const MAX_ATTEMPTS: usize = 10;

/// Entry point: parses the command line and runs the command.
///
/// # Errors
///
/// Returns the command's error (printed by the runtime, exit code 1).
/// A date with its time, if it has one.
fn with_time(date: &Option<String>, time: &Option<String>) -> Option<String> {
    let date = date.as_ref()?;
    Some(time.as_ref().map_or_else(|| date.clone(), |time| format!("{date} {time}")))
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    run_with_retries(&Storage::new()?, &cli.command)
}

/// Runs the command, starting over with the latest board if it changed before
/// the command could save.
///
/// Repeating the whole command is safe because a refused save writes nothing,
/// and it means ids and names are checked against the latest board.
///
/// # Errors
///
/// See [`run`]. Fails with [`BoardChanged`] if the last attempt is refused too.
fn run_with_retries(storage: &Storage, command: &Commands) -> Result<()> {
    for _ in 1..MAX_ATTEMPTS {
        match run(storage, command.clone()) {
            Err(e) if e.is::<BoardChanged>() => continue,
            result => return result,
        }
    }
    run(storage, command.clone())
}

/// Loads the board, runs one command and saves the board if the command
/// changed it.
///
/// The board is loaded from [`Storage`] before any command runs. Commands save
/// the whole document only after they succeed; `list` never saves.
///
/// # Errors
///
/// Returns an error if storage fails or a command is invalid: unknown context
/// or column id, no task matching the id prefix, or a duplicate context or column id.
fn run(storage: &Storage, command: Commands) -> Result<()> {
    let (mut data, version) = storage.load()?;
    let version = version.as_deref();

    match command {
        Commands::Tui => tui::run(storage)?,
        Commands::Add { title, context, status, due, start, goal, description } => {
            if !data.contexts.iter().any(|c| c.id == context) {
                bail!("Context '{}' does not exist.", context);
            }
            if !data.columns.iter().any(|c| c.id == status) {
                bail!("Column status '{}' does not exist.", status);
            }

            let goal_id = match goal {
                Some(goal) => Some(goals::resolve_goal(&storage.planning()?, &goal)?),
                None => None,
            };

            let task = Task {
                id: Uuid::new_v4().to_string(),
                title,
                description: description.unwrap_or_default(),
                status,
                context_id: context.clone(),
                created_at: now(),
                updated_at: now(),
                due_date: due.filter(|d| d != "none"),
                due_time: None,
                start_date: start.filter(|d| d != "none"),
                start_time: None,
                goal_id,
                extra: Default::default(),
            };

            let title = task.title.clone();
            data.tasks.push(task);
            storage.save(&data, version)?;
            println!("Added task: {title}");
        }
        Commands::List { context, status } => {
            let mut table = Table::new();
            table.set_header(vec![
                Cell::new("ID").add_attribute(Attribute::Bold).fg(Color::Cyan),
                Cell::new("Title").add_attribute(Attribute::Bold),
                Cell::new("Context").add_attribute(Attribute::Bold).fg(Color::Green),
                Cell::new("Status").add_attribute(Attribute::Bold).fg(Color::Yellow),
                Cell::new("Due").add_attribute(Attribute::Bold).fg(Color::Magenta),
                Cell::new("Updated").add_attribute(Attribute::Bold).fg(Color::DarkGrey),
            ]);

            // Sort contexts and columns by position for lookup
            let mut sorted_tasks = data.tasks.clone();
            
            sorted_tasks.sort_by(|a, b| {
                let ctx = |t: &Task| data.contexts.iter().find(|c| c.id == t.context_id).map_or(0.0, |c| position_of(&c.position));
                let col = |t: &Task| data.columns.iter().find(|c| c.id == t.status).map_or(0.0, |c| position_of(&c.position));

                ctx(a).total_cmp(&ctx(b)).then(col(a).total_cmp(&col(b)))
            });

            let filtered_tasks = sorted_tasks.iter().filter(|t| {
                let context_match = context.as_ref().is_none_or(|c| &t.context_id == c);
                let status_match = status.as_ref().is_none_or(|s| &t.status == s);
                context_match && status_match
            });

            for task in filtered_tasks {
                let short_id = task.id.chars().take(8).collect::<String>();
                table.add_row(vec![
                    short_id,
                    task.title.clone(),
                    task.context_id.clone(),
                    task.status.clone(),
                    with_time(&task.due_date, &task.due_time).unwrap_or_default(),
                    short_time(&task.updated_at),
                ]);
            }

            println!("{}", table);
        }
        Commands::Move { task_id, status, context } => {
            let id = resolve_prefix(&data.tasks, &task_id)?;
            if let Some(s) = &status
                && !data.columns.iter().any(|c| &c.id == s)
            {
                bail!("Column '{}' does not exist.", s);
            }
            if let Some(c) = &context
                && !data.contexts.iter().any(|x| &x.id == c)
            {
                bail!("Context '{}' does not exist.", c);
            }
            let task = data.tasks.iter_mut().find(|t| t.id == id).expect("resolved id exists");
            if let Some(s) = status {
                task.status = s;
            }
            if let Some(c) = context {
                task.context_id = c;
            }
            task.updated_at = now();
            let title = task.title.clone();
            storage.save(&data, version)?;
            println!("Moved task '{title}'");
        }
        Commands::Due { task_id, date } => {
            let id = resolve_prefix(&data.tasks, &task_id)?;
            let task = data.tasks.iter_mut().find(|t| t.id == id).expect("resolved id exists");
            task.due_date = Some(date).filter(|d| d != "none");
            if task.due_date.is_none() {
                task.due_time = None;
            }
            task.updated_at = now();
            let (title, due) = (task.title.clone(), with_time(&task.due_date, &task.due_time));
            storage.save(&data, version)?;
            match due {
                Some(d) => println!("Task '{title}' is due {d}"),
                None => println!("Cleared due date of '{title}'"),
            }
        }
        Commands::Start { task_id, date } => {
            let id = resolve_prefix(&data.tasks, &task_id)?;
            let task = data.tasks.iter_mut().find(|t| t.id == id).expect("resolved id exists");
            task.start_date = Some(date).filter(|d| d != "none");
            if task.start_date.is_none() {
                task.start_time = None;
            }
            task.updated_at = now();
            let (title, start) = (task.title.clone(), with_time(&task.start_date, &task.start_time));
            storage.save(&data, version)?;
            match start {
                Some(d) => println!("Task '{title}' starts {d}"),
                None => println!("Cleared start date of '{title}'"),
            }
        }
        Commands::Link { task_id, goal_id } => {
            let id = resolve_prefix(&data.tasks, &task_id)?;
            let goal = match goal_id.as_str() {
                "none" => None,
                prefix => Some(goals::resolve_goal(&storage.planning()?, prefix)?),
            };
            let task = data.tasks.iter_mut().find(|t| t.id == id).expect("resolved id exists");
            task.goal_id = goal;
            task.updated_at = now();
            let message = if task.goal_id.is_some() { "Linked" } else { "Unlinked" };
            let title = task.title.clone();
            storage.save(&data, version)?;
            println!("{message} task '{title}'");
        }
        Commands::Goal { command } => goals::run(storage, command)?,
        Commands::Sprint { command } => sprints::run(storage, &data, command)?,
        Commands::Settings { goal_cap, sprint_days, day_hours } => {
            let planning = if goal_cap.is_some() || sprint_days.is_some() || day_hours.is_some() {
                let changes = SettingsChanges { goal_cap, sprint_days, day_hours, work_column: None };
                storage.change_planning(Method::PATCH, "planning/settings", &changes)?
            } else {
                storage.planning()?
            };
            println!("Goal cap: {}", planning.settings.goal_cap);
            println!("Sprint length: {} days", planning.settings.sprint_days);
            println!("Hours to plan in a day: {}", planning.settings.day_hours);
        }
        Commands::Delete { task_id } => {
            let id = resolve_prefix(&data.tasks, &task_id)?;
            data.tasks.retain(|t| t.id != id);
            storage.save(&data, version)?;
            println!("Task deleted successfully.");
        }
        Commands::AddContext { name } => {
            let id = name.to_lowercase().trim().replace(' ', "-");
            if data.contexts.iter().any(|c| c.id == id) {
                bail!("Context with ID '{}' already exists.", id);
            }

            let context = Context {
                id: id.clone(),
                name,
                position: Some((data.contexts.len() as i64 + 1).into()),
                extra: Default::default(),
            };

            data.contexts.push(context);
            storage.save(&data, version)?;
            println!("Context '{}' added successfully.", id);
        }
        Commands::AddColumn { name } => {
            let id = name.to_lowercase().trim().replace(' ', "-");
            if data.columns.iter().any(|c| c.id == id) {
                bail!("Column with ID '{}' already exists.", id);
            }

            let column = Column {
                id: id.clone(),
                name,
                position: Some((data.columns.len() as i64 + 1).into()),
                extra: Default::default(),
            };

            data.columns.push(column);
            storage.save(&data, version)?;
            println!("Column '{}' added successfully.", id);
        }
        Commands::Archive { command } => archive::run(storage, &data, command)?,
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{self, reply};
    use serde_json::json;

    /// The server's answer to a load: a board at version `etag` with one task.
    fn board_reply(etag: &str, task: &str) -> String {
        let board = json!({
            "tasks": [{
                "id": task, "title": task, "status": "todo", "contextId": "work",
                "createdAt": "", "updatedAt": ""
            }],
            "contexts": [{ "id": "work", "name": "Work" }],
            "columns": [{ "id": "todo", "name": "To Do" }]
        });
        reply("200 OK", &format!("ETag: \"{etag}\"\r\n"), &board.to_string())
    }

    fn add(title: &str) -> Commands {
        Commands::Add {
            title: title.into(),
            context: "work".into(),
            status: "todo".into(),
            due: None,
            start: None,
            goal: None,
            description: None,
        }
    }

    #[test]
    fn refused_save_is_redone_on_the_latest_board() {
        let (url, requests) = test_server::start(vec![
            board_reply("v1", "old"),
            reply("412 Precondition Failed", "", ""),
            board_reply("v2", "theirs"),
            reply("200 OK", "", ""),
        ]);
        run_with_retries(&Storage::remote(url), &add("mine")).unwrap();

        let save = requests.iter().nth(3).unwrap();
        assert!(save.to_lowercase().contains("if-match: \"v2\""), "{save}");
        assert!(save.contains("theirs") && save.contains("mine"), "{save}");
        assert!(!save.contains("old"), "{save}");
    }

    #[test]
    fn gives_up_when_the_board_keeps_changing() {
        let replies = (0..MAX_ATTEMPTS)
            .flat_map(|_| [board_reply("v1", "a"), reply("412 Precondition Failed", "", "")])
            .collect();
        let (url, requests) = test_server::start(replies);
        let err = run_with_retries(&Storage::remote(url), &add("b")).unwrap_err();
        assert!(err.is::<BoardChanged>());
        assert_eq!(requests.iter().count(), 2 * MAX_ATTEMPTS);
    }

    #[test]
    fn other_errors_are_not_retried() {
        let (url, requests) = test_server::start(vec![
            board_reply("v1", "a"),
            reply("500 Internal Server Error", "", ""),
        ]);
        let err = run_with_retries(&Storage::remote(url), &add("b")).unwrap_err();
        assert!(err.to_string().contains("500"), "{err}");
        assert_eq!(requests.iter().count(), 2);
    }

    #[test]
    fn a_date_is_shown_with_its_time() {
        let text = |text: &str| Some(text.to_owned());
        assert_eq!(with_time(&text("2026-03-04"), &text("17:05")), text("2026-03-04 17:05"));
        assert_eq!(with_time(&text("2026-03-04"), &None), text("2026-03-04"));
        assert_eq!(with_time(&None, &text("17:05")), None);
    }

    #[test]
    fn due_input_is_strict_and_none_clears() {
        assert_eq!(parse_due("2026-03-04").unwrap(), "2026-03-04");
        assert_eq!(parse_due("NONE").unwrap(), "none");
        for bad in ["", "2026-3-4", "2026-02-30", "tomorrow", "04/03/2026", "2026-03-04 "] {
            assert!(parse_due(bad).is_err(), "{bad}");
        }
    }
}
