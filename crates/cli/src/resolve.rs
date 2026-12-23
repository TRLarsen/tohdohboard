//! Resolving a user-typed id prefix to exactly one task or goal.
//!
//! Commands that change or remove tasks go through [`resolve_prefix`], so a
//! short or empty prefix can never silently act on the wrong (or on every) task.

use crate::display::short_id;
use tohdohboard_types::Task;
use anyhow::{Result, bail};

/// Most candidates listed in an "ambiguous prefix" error.
const MAX_LISTED: usize = 10;

/// Finds the one task whose id starts with `prefix`. See [`resolve_id`].
///
/// # Errors
///
/// See [`resolve_id`].
pub fn resolve_prefix<'a>(
    tasks: impl IntoIterator<Item = &'a Task>,
    prefix: &str,
) -> Result<String> {
    resolve_id("Task", tasks.into_iter().map(|t| (t.id.as_str(), t.title.as_str())), prefix)
}

/// Finds the one item, given as id and title, whose id starts with `prefix`
/// (case-insensitive) and returns its id as stored. An id equal to `prefix`
/// wins over longer ids that merely start with it. `what` names the kind of
/// item in errors.
///
/// # Errors
///
/// * `prefix` is empty (it would match everything);
/// * no item matches;
/// * several match: the error lists up to ten candidates (short id and title)
///   so the caller can retype a longer prefix.
pub fn resolve_id<'a>(
    what: &str,
    items: impl IntoIterator<Item = (&'a str, &'a str)>,
    prefix: &str,
) -> Result<String> {
    if prefix.is_empty() {
        bail!("{what} ID prefix must not be empty.");
    }
    let needle = prefix.to_ascii_lowercase();
    let matches: Vec<_> = items
        .into_iter()
        .filter(|(id, _)| id.to_ascii_lowercase().starts_with(&needle))
        .collect();
    if let [only] = matches
        .iter()
        .filter(|(id, _)| id.eq_ignore_ascii_case(prefix))
        .collect::<Vec<_>>()
        .as_slice()
    {
        return Ok(only.0.to_owned());
    }
    match matches.as_slice() {
        [] => bail!("{what} with ID starting with '{prefix}' not found."),
        [only] => Ok(only.0.to_owned()),
        many => {
            let mut msg = format!("ID prefix '{prefix}' is ambiguous, it matches {}:", many.len());
            for (id, title) in many.iter().take(MAX_LISTED) {
                msg.push_str(&format!("\n  {}  {title}", short_id(id)));
            }
            if many.len() > MAX_LISTED {
                msg.push_str(&format!("\n  ... and {} more", many.len() - MAX_LISTED));
            }
            bail!(msg)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, title: &str) -> Task {
        Task {
            id: id.into(),
            title: title.into(),
            description: String::new(),
            status: "todo".into(),
            context_id: "work".into(),
            created_at: String::new(),
            updated_at: String::new(),
            due_date: None,
            due_time: None,
            start_date: None,
            start_time: None,
            goal_id: None,
            extra: Default::default(),
        }
    }

    fn board() -> Vec<Task> {
        vec![
            task("abc00000-0000-4000-8000-000000000001", "first"),
            task("abd00000-0000-4000-8000-000000000002", "second"),
            task("f0000000-0000-4000-8000-000000000003", "third"),
        ]
    }

    #[test]
    fn unique_prefix_resolves() {
        let tasks = board();
        assert_eq!(resolve_prefix(&tasks, "abc").unwrap(), tasks[0].id);
        assert_eq!(resolve_prefix(&tasks, "F0").unwrap(), tasks[2].id);
        assert_eq!(resolve_prefix(&tasks, &tasks[1].id).unwrap(), tasks[1].id);
    }

    #[test]
    fn odd_ids_match_case_insensitively_and_exact_wins() {
        let tasks = vec![task("Task-1", "one"), task("task-12", "twelve")];
        assert_eq!(resolve_prefix(&tasks, "task-1").unwrap(), "Task-1");
        assert_eq!(resolve_prefix(&tasks, "TASK-12").unwrap(), "task-12");
        assert!(resolve_prefix(&tasks, "task").is_err());
    }

    #[test]
    fn empty_prefix_is_rejected() {
        let err = resolve_prefix(&board(), "").unwrap_err().to_string();
        assert!(err.contains("empty"), "{err}");
    }

    #[test]
    fn missing_prefix_is_rejected() {
        let err = resolve_prefix(&board(), "zz").unwrap_err().to_string();
        assert!(err.contains("not found"), "{err}");
    }

    #[test]
    fn ambiguous_prefix_lists_candidates() {
        let err = resolve_prefix(&board(), "ab").unwrap_err().to_string();
        assert!(err.contains("ambiguous"), "{err}");
        assert!(err.contains("abc00000  first") && err.contains("abd00000  second"), "{err}");
        assert!(!err.contains("third"), "{err}");
    }
}
