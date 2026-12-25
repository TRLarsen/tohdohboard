//! Changes that the user makes. A change says only what the user did, so that
//! it can be made on the latest board, whatever else has changed there.

use crate::display::now;
use tohdohboard_types::{SprintTask, Task, TohdohBoardData};

use crate::tui::server::Snapshot;

/// Something that the user changed.
#[derive(Debug, Clone)]
pub enum Change {
    /// Moves a task to another column or swimlane. What is unset stays.
    Move { task_id: String, column: Option<String>, lane: Option<String> },
    /// Adds a task, or changes it if it was `opened` from the board.
    Save { opened: Option<Box<Task>>, edited: Box<Task> },
    /// Deletes a task.
    Delete { task_id: String },
    /// Moves a task to the archive.
    Archive { task_id: String },
    /// Puts a task into the open sprint, or takes it out.
    Sprint { sprint_id: String, task_id: String, is_in: bool },
}

/// Why a change can't be made on the latest board.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("This task is no longer on the board.")]
    Gone,
    #[error("Its swimlane or column is no longer on the board.")]
    NoPlace,
    /// The same fields were changed elsewhere.
    #[error("Also changed elsewhere: {fields}. Save again to keep yours, or press Esc twice to keep theirs.")]
    Clash { fields: String, latest: Box<Task> },
}

impl Change {
    pub fn task_id(&self) -> &str {
        match self {
            Self::Save { edited, .. } => &edited.id,
            Self::Move { task_id, .. } | Self::Delete { task_id } | Self::Archive { task_id } | Self::Sprint { task_id, .. } => task_id,
        }
    }

    /// Makes the change on `board`, as far as it is about the board.
    ///
    /// # Errors
    ///
    /// See [`Refusal`]. The board is then unchanged.
    pub fn apply(&self, board: &mut TohdohBoardData) -> Result<(), Refusal> {
        let index = board.tasks.iter().position(|t| t.id == self.task_id());
        let has_lane = |id: &String| board.contexts.iter().any(|c| c.id == *id);
        let has_column = |id: &String| board.columns.iter().any(|c| c.id == *id);
        match self {
            Self::Move { column, lane, .. } => {
                if !lane.iter().all(has_lane) || !column.iter().all(has_column) {
                    return Err(Refusal::NoPlace);
                }
                let task = &mut board.tasks[index.ok_or(Refusal::Gone)?];
                task.status = column.clone().unwrap_or_else(|| task.status.clone());
                task.context_id = lane.clone().unwrap_or_else(|| task.context_id.clone());
                task.updated_at = now();
            }
            Self::Save { opened, edited } => {
                let is_same_place = opened.as_ref().is_some_and(|t| t.context_id == edited.context_id && t.status == edited.status);
                if !is_same_place && (!has_lane(&edited.context_id) || !has_column(&edited.status)) {
                    return Err(Refusal::NoPlace);
                }
                let mut task = match (index, opened) {
                    (Some(index), Some(opened)) => merge(&board.tasks[index], opened, edited)?,
                    (None, Some(_)) => return Err(Refusal::Gone),
                    // It can be there already, if the answer to an earlier try got lost.
                    (_, None) => (**edited).clone(),
                };
                task.updated_at = now();
                match index {
                    Some(index) => board.tasks[index] = task,
                    None => board.tasks.push(task),
                }
            }
            Self::Delete { .. } | Self::Archive { .. } => {
                board.tasks.remove(index.ok_or(Refusal::Gone)?);
            }
            Self::Sprint { .. } => {}
        }
        Ok(())
    }

    /// Shows the change at once, before the server has it.
    ///
    /// # Errors
    ///
    /// See [`Change::apply`].
    pub fn preview(&self, latest: &mut Snapshot) -> Result<(), Refusal> {
        if let (Self::Sprint { task_id, is_in, .. }, Some(open)) = (self, &mut latest.planning.sprint) {
            open.sprint.tasks.retain(|t| t.task_id != *task_id);
            if *is_in {
                let task = SprintTask { task_id: task_id.clone(), added_at: now(), outcome: None, extra: Default::default() };
                open.sprint.tasks.push(task);
            }
        }
        self.apply(&mut latest.board)
    }
}

/// `latest` with what differs between `opened` and `edited`. Everything else
/// stays, such as fields that this app doesn't know.
fn merge(latest: &Task, opened: &Task, edited: &Task) -> Result<Task, Refusal> {
    fn field<T: PartialEq>(name: &'static str, clashes: &mut Vec<&str>, latest: &mut T, opened: T, edited: T) {
        if edited == opened {
            return;
        }
        if *latest != opened && *latest != edited {
            clashes.push(name);
        }
        *latest = edited;
    }
    // A time means nothing without its date.
    let start = |t: &Task| (t.start_date.clone(), t.start_time.clone());
    let due = |t: &Task| (t.due_date.clone(), t.due_time.clone());

    let mut task = latest.clone();
    let (mut new_start, mut new_due) = (start(latest), due(latest));
    let mut clashes = Vec::new();
    field("title", &mut clashes, &mut task.title, opened.title.clone(), edited.title.clone());
    field("description", &mut clashes, &mut task.description, opened.description.clone(), edited.description.clone());
    field("swimlane", &mut clashes, &mut task.context_id, opened.context_id.clone(), edited.context_id.clone());
    field("column", &mut clashes, &mut task.status, opened.status.clone(), edited.status.clone());
    field("start", &mut clashes, &mut new_start, start(opened), start(edited));
    field("due", &mut clashes, &mut new_due, due(opened), due(edited));
    field("goal", &mut clashes, &mut task.goal_id, opened.goal_id.clone(), edited.goal_id.clone());
    if !clashes.is_empty() {
        return Err(Refusal::Clash { fields: clashes.join(", "), latest: Box::new(latest.clone()) });
    }
    (task.start_date, task.start_time) = new_start;
    (task.due_date, task.due_time) = new_due;
    Ok(task)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn task(more: Value) -> Task {
        let mut task = json!({
            "id": "a", "title": "Title", "status": "todo", "contextId": "work", "createdAt": "", "updatedAt": "", "color": "red"
        });
        task.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(task).unwrap()
    }

    fn board(tasks: Vec<Task>) -> TohdohBoardData {
        let mut board: TohdohBoardData = serde_json::from_value(json!({
            "tasks": [], "contexts": [{ "id": "work", "name": "Work" }], "columns": [{ "id": "todo", "name": "To Do" }]
        }))
        .unwrap();
        board.tasks = tasks;
        board
    }

    fn save(opened: Option<Task>, edited: Task) -> Change {
        Change::Save { opened: opened.map(Box::new), edited: Box::new(edited) }
    }

    #[test]
    fn an_edit_keeps_what_changed_elsewhere() {
        let mut board = board(vec![task(json!({ "description": "theirs", "dueDate": "2026-01-02", "color": "blue" }))]);
        let change = save(Some(task(json!({}))), task(json!({ "title": "Mine", "startDate": "2026-01-01" })));
        change.apply(&mut board).unwrap();
        let saved = &board.tasks[0];
        assert_eq!((saved.title.as_str(), saved.description.as_str()), ("Mine", "theirs"));
        assert_eq!((saved.start_date.as_deref(), saved.due_date.as_deref()), (Some("2026-01-01"), Some("2026-01-02")));
        assert_eq!(saved.extra["color"], "blue");
        assert_ne!(saved.updated_at, "");
    }

    #[test]
    fn the_same_field_changed_elsewhere_is_a_clash() {
        let mut board = board(vec![task(json!({ "title": "Theirs", "dueTime": "10:00" }))]);
        let edited = task(json!({ "title": "Mine", "dueDate": "2026-01-02" }));
        match save(Some(task(json!({}))), edited.clone()).apply(&mut board) {
            Err(Refusal::Clash { fields, latest }) => assert_eq!((fields.as_str(), latest.title.as_str()), ("title, due", "Theirs")),
            other => panic!("{other:?}"),
        }
        assert_eq!(board.tasks[0].title, "Theirs");
        // Trying again after the answer to a save got lost.
        board.tasks[0] = edited.clone();
        save(Some(task(json!({}))), edited).apply(&mut board).unwrap();
    }

    #[test]
    fn a_new_task_is_added_once() {
        let mut board = board(vec![]);
        for title in ["Title", "Second try"] {
            save(None, task(json!({ "title": title }))).apply(&mut board).unwrap();
        }
        assert_eq!(board.tasks.len(), 1);
        assert_eq!(board.tasks[0].title, "Second try");
    }

    #[test]
    fn what_is_gone_cant_be_changed() {
        let mut empty = board(vec![]);
        for change in [
            Change::Delete { task_id: "a".into() },
            Change::Move { task_id: "a".into(), column: Some("todo".into()), lane: None },
            save(Some(task(json!({}))), task(json!({ "title": "x" }))),
        ] {
            assert!(matches!(change.apply(&mut empty), Err(Refusal::Gone)), "{change:?}");
        }
        let mut board = board(vec![task(json!({}))]);
        let change = Change::Move { task_id: "a".into(), column: None, lane: Some("gone".into()) };
        assert!(matches!(change.apply(&mut board), Err(Refusal::NoPlace)));
        assert!(matches!(save(None, task(json!({ "status": "gone" }))).apply(&mut board), Err(Refusal::NoPlace)));
    }
}
