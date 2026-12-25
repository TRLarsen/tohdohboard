# TohdohBoard CLI

A native Rust terminal task manager for TohdohBoard.

## Overview
Manage your TohdohBoard tasks natively from the command line using this fast, compiled Rust binary. It uses the exact same data schema as the web app.

## Global Installation (Alias: tohdoh)

To use the `tohdoh` command from anywhere in your terminal:

```bash
cd tohdohboard
cargo install --path crates/cli
```

*Make sure your cargo bin directory (usually `~/.cargo/bin`) is in your `$PATH`.*

## Connecting to the Server

The board lives on the [server](../server), so the CLI needs its address:

```bash
export TOHDOH_URL="http://<your-server-ip>:3001/api/data"
tohdoh list
```

Add this export to your `.bashrc` or `.zshrc` to make it permanent.

`TOHDOH_URL` is the full URL of `/api/data`. Other endpoints (the archive, goals and sprints) are derived from it by replacing the trailing `/data`, so it must end in `/data`.

If the board is changed elsewhere while a command is running, the server refuses the save instead of losing that change, and the CLI repeats the command on the latest board. If the board keeps changing, the command fails after 10 attempts and nothing is saved. This needs a server that sends board versions. With an older one, the last save wins.

Older versions of the CLI could work without a server, on `~/.tohdohboard/data.json`. The server reads that same file by default, so if you have such a board, start the server on that machine to keep using it.

Fields the CLI does not know about (added by other clients) are preserved when it saves.

## Building and Running Locally

```bash
cargo build --release -p tohdohboard-cli
```

The binary will be located in `target/release/tohdoh` at the top of the repository.

## Usage

Contexts and columns are referred to by their **id** (e.g. `work`, `todo`), not by display name (`To Do`). The default board has contexts `work`, `school`, `projects` and columns `todo`, `doing`, `done`.

* **Add a task**:
  `tohdoh add "Title" --context work --status todo "Description"`
  (`--status` defaults to `todo`; the description is optional)
* **List tasks**:
  `tohdoh list` (optionally `--context work` and/or `--status todo`)
* **Due dates**:
  `tohdoh add "Title" --context work --due 2026-12-01` or `tohdoh due <TASK_ID_PREFIX> 2026-12-01` (`none` clears it).
  Dates you type must be `YYYY-MM-DD` (a real calendar date). `list` shows the date, and the time if there is one, in a `Due` column. The date is stored as `dueDate` for other clients, such as the web app; a `dueDate` already on a task is passed through untouched.
* **Start dates**:
  `tohdoh add "Title" --context work --start 2026-11-20` or `tohdoh start <TASK_ID_PREFIX> 2026-11-20` (`none` clears it).
* **Times of day**:
  Add a time after the date, as `HH:MM` on a 24-hour clock: `tohdoh due <TASK_ID_PREFIX> 2026-12-01 17:00` or `tohdoh start <TASK_ID_PREFIX> 2026-11-20 9:30`.
  For a new task, use `--due-time 17:00` with `--due`, and `--start-time 9:30` with `--start`. (Right after the date, the time would become the description.)
  If you change only the date, the time stays. `none` in place of the time removes it, and clearing the date removes both.
* **Goals**:
  `tohdoh goal list` shows visions, goals and smaller goals with their progress (`--all` includes closed ones).
  `tohdoh goal add "Submit a paper" --by 2027-02-26`, `tohdoh goal add "First draft" --part-of <GOAL_ID_PREFIX>`,
  `tohdoh goal add "Contact every home" --count 60 --unit homes`, `tohdoh goal add "A sentence" --vision`,
  `tohdoh goal log <GOAL_ID_PREFIX> --amount 14 "North side"`,
  `tohdoh goal set <GOAL_ID_PREFIX> --state done` (or `active`, `later`, `dropped`; see `tohdoh goal set --help`).
  `tohdoh link <TASK_ID_PREFIX> <GOAL_ID_PREFIX>` makes a task count towards a goal (`none` unlinks it).
* **Sprints**:
  `tohdoh sprint start --focus "First draft"`, `tohdoh sprint add <TASK_ID_PREFIX>...`, `tohdoh sprint remove <TASK_ID_PREFIX>...`, `tohdoh sprint show`.
  Ending a sprint needs a decision for each unfinished task:
  `tohdoh sprint end --carry <TASK_ID_PREFIX>... --backlog <TASK_ID_PREFIX>... --drop <TASK_ID_PREFIX>... --next 2027-01-05`.
  Dropped tasks move to the archive.
* **Goal cap and sprint length**:
  `tohdoh settings`, `tohdoh settings --goal-cap 3 --sprint-days 14 --day-hours 6`
* **Move a task**:
  `tohdoh move <TASK_ID_PREFIX> --status done --context projects`
* **Delete a task**:
  `tohdoh delete <TASK_ID_PREFIX>`

  An id prefix must match exactly one task: an empty or ambiguous prefix is an error that lists the candidates (`move`, `delete` and the `archive` commands all behave this way).
* **Archive**:
  `tohdoh archive done` archives every task in the `done` column (`--status <column>` and `--context <id>` narrow it),
  `tohdoh archive add <TASK_ID_PREFIX>...` archives specific tasks,
  `tohdoh archive list` shows the archive, `tohdoh archive restore <ID_PREFIX>...` brings tasks back.

  Archived tasks are removed from the board, not deleted. The CLI only archives on request; archiving old done tasks *automatically* is the server's job (see `[archive]` in its `config.toml`), so no age thresholds are configured here.
* **Add a context / column**:
  `tohdoh add-context "Side Projects"` / `tohdoh add-column "In Review"`
  (ids are derived from the name: `side-projects`, `in-review`)

## Documentation

The source is documented with Rustdoc, including private items. To build and open it:

```bash
cargo doc -p tohdohboard-cli --no-deps --document-private-items --open
```
