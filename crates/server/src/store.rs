//! On-disk storage of boards: `data.json`, `archive.json`, `planning.json`,
//! `blocks.json`, `repeats.json`, `worked.json` and `moves.jsonl` in one directory.
//!
//! Writes are atomic (temporary file, `fsync`, rename), so a crash never leaves
//! a half-written file behind. All access to one board directory is serialized
//! by a per-board lock ([`Board::with_files`]), so read-modify-write sequences
//! such as the archive sweep cannot interleave.

use std::collections::HashMap;
use std::fs;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result};
use chrono::Utc;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tohdohboard_types::{Column, Context, TohdohBoardData};

use crate::archive::timestamp;
use crate::blocks::Blocks;
use crate::moves;
use crate::planning::Planning;
use crate::repeats::Repeats;
use crate::work::Corrections;

/// File name of the board document.
pub const DATA_FILE: &str = "data.json";
/// File name of the archive.
pub const ARCHIVE_FILE: &str = "archive.json";
/// File name of the goals, sprints and their settings.
pub const PLANNING_FILE: &str = "planning.json";
/// File name of the time blocks.
pub const BLOCKS_FILE: &str = "blocks.json";
/// File name of the tasks that come back as a new card.
pub const REPEATS_FILE: &str = "repeats.json";
/// File name of the corrections to worked time ([`work`](crate::work)).
pub const WORKED_FILE: &str = "worked.json";
/// File name of the history of task moves ([`moves`]).
pub const MOVES_FILE: &str = "moves.jsonl";

/// The board served when no `data.json` exists yet: no tasks, the contexts
/// `work`, `school` and `projects`, and the columns `todo`, `doing` and `done`.
pub fn default_board() -> Value {
    let context = |id: &str, name: &str, position: i32| Context {
        id: id.into(),
        name: name.into(),
        position: Some(position.into()),
        extra: Default::default(),
    };
    let column = |id: &str, name: &str, position: i32| Column {
        id: id.into(),
        name: name.into(),
        position: Some(position.into()),
        extra: Default::default(),
    };
    let board = TohdohBoardData {
        tasks: vec![],
        contexts: vec![
            context("work", "Work", 0),
            context("school", "School", 1),
            context("projects", "Projects", 2),
        ],
        columns: vec![
            column("todo", "To Do", 0),
            column("doing", "Doing", 1),
            column("done", "Done", 2),
        ],
        extra: Default::default(),
    };
    serde_json::to_value(board).expect("a board is always valid JSON")
}

/// Hands out [`Board`] handles, one lock per board directory.
#[derive(Debug, Default)]
pub struct Boards {
    locks: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
}

impl Boards {
    /// Returns the handle for the board stored in `dir`.
    pub fn board(&self, dir: PathBuf) -> Board {
        let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        let lock = locks.entry(dir.clone()).or_default().clone();
        Board { dir, lock }
    }
}

/// A handle to one board directory.
#[derive(Debug, Clone)]
pub struct Board {
    dir: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl Board {
    /// Runs `f` with exclusive access to the board's files.
    ///
    /// The closure runs on the blocking thread pool, so it may do plain
    /// synchronous file I/O.
    ///
    /// # Errors
    ///
    /// Returns whatever `f` returns, or an error if the task panicked.
    pub async fn with_files<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&BoardFiles) -> Result<T> + Send + 'static,
    {
        let board = self.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = board.lock.lock().unwrap_or_else(|e| e.into_inner());
            f(&BoardFiles { dir: &board.dir })
        })
        .await
        .context("storage task failed")?
    }
}

/// The files of one board, available while its lock is held.
#[derive(Debug)]
pub struct BoardFiles<'a> {
    dir: &'a Path,
}

impl BoardFiles<'_> {
    /// Reads `data.json`, or the [`default_board`] if it does not exist (or is
    /// empty).
    ///
    /// # Errors
    ///
    /// Fails if the file exists but cannot be read or is not valid JSON. This
    /// is deliberate: answering with the default board would invite the client
    /// to overwrite the real (if damaged) data with it.
    pub fn read_board(&self) -> Result<Value> {
        Ok(read_json(&self.dir.join(DATA_FILE))?.unwrap_or_else(default_board))
    }

    /// Atomically replaces `data.json`, and adds the tasks that moved to
    /// `moves.jsonl`.
    ///
    /// The history is less important than the board, so problems with it are
    /// logged but don't fail the save.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be created or the file cannot be written.
    pub fn write_board(&self, board: &Value) -> Result<()> {
        // Unreadable if the file is damaged and being replaced.
        let before = self.read_board();
        write_json(self.dir, DATA_FILE, board)?;
        let recorded = before.and_then(|before| {
            let lines = moves::between(&before, board, &timestamp(Utc::now()));
            append_lines(&self.dir.join(MOVES_FILE), &lines)
        });
        if let Err(e) = recorded {
            eprintln!("error: could not record task moves: {e:#}");
        }
        Ok(())
    }

    /// Reads `worked.json`; no file means no corrections.
    ///
    /// # Errors
    ///
    /// Same as [`BoardFiles::read_planning`].
    pub fn read_corrections(&self) -> Result<Corrections> {
        self.read_versioned(WORKED_FILE, crate::work::FORMAT_VERSION)
    }

    /// Atomically replaces `worked.json`.
    ///
    /// # Errors
    ///
    /// Same as [`BoardFiles::write_board`].
    pub fn write_corrections(&self, corrections: &Corrections) -> Result<()> {
        write_json(self.dir, WORKED_FILE, &serde_json::to_value(corrections)?)
    }

    /// Reads the text of `moves.jsonl`; no file means no history.
    ///
    /// # Errors
    ///
    /// Fails if the file exists but cannot be read.
    pub fn read_moves(&self) -> Result<String> {
        match fs::read(self.dir.join(MOVES_FILE)) {
            Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(e).context("could not read the history of task moves"),
        }
    }

    /// Reads `planning.json`; no file means no goals and sprints.
    ///
    /// # Errors
    ///
    /// Fails if the file exists but cannot be read, is damaged, or was written
    /// by a newer server.
    pub fn read_planning(&self) -> Result<Planning> {
        self.read_versioned(PLANNING_FILE, crate::planning::FORMAT_VERSION)
    }

    /// Atomically replaces `planning.json`.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be created or the file cannot be written.
    pub fn write_planning(&self, planning: &Planning) -> Result<()> {
        write_json(self.dir, PLANNING_FILE, &serde_json::to_value(planning)?)
    }

    /// Reads `blocks.json`; no file means no time blocks.
    ///
    /// # Errors
    ///
    /// Same as [`BoardFiles::read_planning`].
    pub fn read_blocks(&self) -> Result<Blocks> {
        self.read_versioned(BLOCKS_FILE, crate::blocks::FORMAT_VERSION)
    }

    /// Atomically replaces `blocks.json`.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be created or the file cannot be written.
    pub fn write_blocks(&self, blocks: &Blocks) -> Result<()> {
        write_json(self.dir, BLOCKS_FILE, &serde_json::to_value(blocks)?)
    }

    /// Reads `repeats.json`; no file means that no task repeats.
    ///
    /// # Errors
    ///
    /// Same as [`BoardFiles::read_planning`].
    pub fn read_repeats(&self) -> Result<Repeats> {
        self.read_versioned(REPEATS_FILE, crate::repeats::FORMAT_VERSION)
    }

    /// Atomically replaces `repeats.json`.
    ///
    /// # Errors
    ///
    /// Same as [`BoardFiles::write_board`].
    pub fn write_repeats(&self, repeats: &Repeats) -> Result<()> {
        write_json(self.dir, REPEATS_FILE, &serde_json::to_value(repeats)?)
    }

    /// Reads a file that has a `formatVersion`; the default if there is none.
    fn read_versioned<T: Default + DeserializeOwned>(&self, name: &str, newest: u32) -> Result<T> {
        let path = self.dir.join(name);
        let Some(doc) = read_json(&path)? else {
            return Ok(T::default());
        };
        let version = doc.get("formatVersion").and_then(Value::as_u64);
        anyhow::ensure!(
            version.is_none_or(|v| v <= newest.into()),
            "{} was written by a newer server",
            path.display()
        );
        serde_json::from_value(doc).with_context(|| format!("{} is damaged", path.display()))
    }

    /// Reads the archived tasks from `archive.json` (`{ "tasks": [...] }`);
    /// no file means an empty archive.
    ///
    /// # Errors
    ///
    /// Fails if the file exists but cannot be read or does not have that shape.
    pub fn read_archive(&self) -> Result<Vec<Value>> {
        let path = self.dir.join(ARCHIVE_FILE);
        match read_json(&path)? {
            None => Ok(Vec::new()),
            Some(Value::Object(mut obj)) => match obj.remove("tasks") {
                Some(Value::Array(tasks)) => Ok(tasks),
                _ => anyhow::bail!("{}: expected a \"tasks\" array", path.display()),
            },
            Some(_) => anyhow::bail!("{}: expected an object", path.display()),
        }
    }

    /// Atomically replaces `archive.json`.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be created or the file cannot be written.
    pub fn write_archive(&self, tasks: &[Value]) -> Result<()> {
        write_json(self.dir, ARCHIVE_FILE, &json!({ "tasks": tasks }))
    }
}

/// Reads and parses a JSON file. `None` if it is missing or blank.
fn read_json(path: &Path) -> Result<Option<Value>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    if text.trim().is_empty() {
        return Ok(None);
    }
    serde_json::from_str(&text)
        .map(Some)
        .with_context(|| format!("{} is not valid JSON", path.display()))
}

/// Appends one line of JSON per value. Starts on a new line even if a crash cut
/// off the last one.
fn append_lines(path: &Path, values: &[Value]) -> Result<()> {
    if values.is_empty() {
        return Ok(());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true).append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    let mut text = String::new();
    if file.metadata()?.len() > 0 {
        let mut last = [0];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            text.push('\n');
        }
    }
    for value in values {
        text.push_str(&format!("{value}\n"));
    }
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(())
}

/// Writes pretty-printed JSON to `dir/name` via a temporary file and rename.
fn write_json(dir: &Path, name: &str, value: &Value) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let path = dir.join(name);
    let tmp = dir.join(format!(".{name}.tmp"));
    let result = (|| -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&tmp)?;
        serde_json::to_writer_pretty(&mut file, value)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        fs::rename(&tmp, &path)?;
        // Persist the rename itself; best effort, not supported everywhere.
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_board_document() {
        let expected = json!({
            "tasks": [],
            "contexts": [
                { "id": "work", "name": "Work", "position": 0 },
                { "id": "school", "name": "School", "position": 1 },
                { "id": "projects", "name": "Projects", "position": 2 }
            ],
            "columns": [
                { "id": "todo", "name": "To Do", "position": 0 },
                { "id": "doing", "name": "Doing", "position": 1 },
                { "id": "done", "name": "Done", "position": 2 }
            ]
        });
        assert_eq!(default_board(), expected);
    }

    #[test]
    fn missing_or_blank_file_is_default_board() {
        let dir = tempfile::tempdir().unwrap();
        let files = BoardFiles { dir: dir.path() };
        assert_eq!(files.read_board().unwrap(), default_board());
        fs::write(dir.path().join(DATA_FILE), "  \n").unwrap();
        assert_eq!(files.read_board().unwrap(), default_board());
        assert!(files.read_archive().unwrap().is_empty());
    }

    #[test]
    fn corrupt_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let files = BoardFiles { dir: dir.path() };
        fs::write(dir.path().join(DATA_FILE), "{ \"tasks\": [").unwrap();
        assert!(files.read_board().is_err());
        // Replacing it still works.
        files.write_board(&default_board()).unwrap();
        assert!(files.read_board().is_ok());
        fs::write(dir.path().join(ARCHIVE_FILE), "[]").unwrap();
        assert!(files.read_archive().is_err());
    }

    #[test]
    fn writes_round_trip_and_leave_no_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a/b");
        let files = BoardFiles { dir: &nested };
        let board = json!({ "tasks": [{ "id": "x", "custom": { "deep": [1, 2] } }], "future": 1 });
        files.write_board(&board).unwrap();
        files.write_archive(&[json!({ "id": "y" })]).unwrap();
        assert_eq!(files.read_board().unwrap(), board);
        assert_eq!(files.read_archive().unwrap(), vec![json!({ "id": "y" })]);
        let mut names: Vec<_> = fs::read_dir(&nested)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, [ARCHIVE_FILE, DATA_FILE, MOVES_FILE]);
    }

    #[test]
    fn a_newer_or_damaged_planning_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let files = BoardFiles { dir: dir.path() };
        assert!(files.read_planning().unwrap().goals.is_empty());
        for text in ["{ \"formatVersion\": 2 }", "{}", "[]"] {
            fs::write(dir.path().join(PLANNING_FILE), text).unwrap();
            assert!(files.read_planning().is_err(), "{text}");
        }
    }

    #[test]
    fn a_cut_off_history_line_does_not_spoil_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MOVES_FILE);
        fs::write(&path, "{\"at").unwrap();
        append_lines(&path, &[json!(1), json!(2)]).unwrap();
        append_lines(&path, &[json!(3)]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"at\n1\n2\n3\n");
    }

    #[test]
    fn same_dir_shares_a_lock() {
        let boards = Boards::default();
        let a = boards.board("/x".into());
        let b = boards.board("/x".into());
        let c = boards.board("/y".into());
        assert!(Arc::ptr_eq(&a.lock, &b.lock));
        assert!(!Arc::ptr_eq(&a.lock, &c.lock));
    }
}
