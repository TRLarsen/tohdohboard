# TohdohBoard Backend (Server)

A local REST API backend for the TohdohBoard ecosystem, built with Rust and Axum.

## Overview
This server allows the [web app](../../web) and the [CLI](../cli) to sync state using a single source of truth. It reads and writes the board as JSON files on the local disk.

## Running Locally

From the top of the repository:

```bash
cargo run -p tohdohboard-server
```

By default, the server runs on `0.0.0.0:3001` and is accessible across your Tailnet.

## Configuration

Settings are read from a TOML file at `$TOHDOH_CONFIG`, or else
`~/.config/tohdohboard/config.toml`. Without a file there the defaults apply:
listen on `0.0.0.0:3001` and keep the board in `~/.tohdohboard/data.json`. A
file named by `TOHDOH_CONFIG` must exist; the server refuses to start rather
than fall back to the defaults. Every key is documented in
[`config.example.toml`](config.example.toml); unknown keys are an error.

```bash
TOHDOH_CONFIG=./config.toml cargo run -p tohdohboard-server
```

If `data.json`, `archive.json`, `planning.json`, `blocks.json` or `worked.json` exists but is not valid JSON, the server
answers `500` instead of serving an empty board, so no client overwrites the
damaged file. Repair or move it aside to recover. Files are written atomically (temporary file + rename).

## Web app

The server can also deliver the [web app](../../web), so the board and the API
share one address and one process. Build it with `npm ci && npm run build` in
`web/`, then set this above the `[archive]` line of `config.toml`:

```toml
web_dir = "/home/your-username/Applications/tohdohboard/web/out"
```

Restart the server and open `http://<your-server>:3001`. Without `web_dir` only
the API is served.

## Saving without overwriting other changes

`PUT /api/data` replaces the whole board, so two clients saving at once could
undo each other's changes. To prevent that, use the board's version:

1. `GET /api/data` returns the version in the `ETag` header.
2. Send that value as `If-Match` with `PUT /api/data`.
3. `200` means saved. If the response has an `ETag`, use it for the next save;
   if not, archived tasks were dropped, so load the board again.
4. `412 Precondition Failed` means the board changed in the meantime and nothing
   was saved. Load it again and reapply the change.

Archiving, restoring and the automatic archive sweep change the board too, so
load it again after archiving or restoring. `If-Match` is optional: without it
the save always overwrites, as before.

## Archive

Finished tasks are moved off the board into `archive.json` (next to
`data.json`), which keeps the board small and every client uncluttered. When a
client loads the board (`GET /api/data`), tasks in the `done` column that were
not updated for 14 days are archived. Archived tasks are kept forever unless
`delete_after_days` is set. See the `[archive]` section of the example config.

| Route | Body | Response |
|---|---|---|
| `GET /api/archive` | | `{ "tasks": [...] }`, newest first; each task has `archivedAt` |
| `POST /api/archive` | `{ "taskIds": ["..."] }` | `{ "archived": n }` |
| `POST /api/archive/restore` | `{ "taskIds": ["..."] }` | `{ "restored": n }` |

A `PUT /api/data` that still contains an archived task drops it, so a client
with a stale copy cannot bring it back; restore it instead.

## Goals and sprints

Goals, sprints and their settings are stored in `planning.json` (next to
`data.json`), apart from the board, so changing a goal never conflicts with
someone moving a task.

- A **vision** is a direction for a year or more. A **goal** takes about one to
  three months, and can be split into smaller goals. The server works out a
  goal's progress from its log if it has a number to reach (14 of 60 homes),
  else from its smaller goals, else from the tasks whose `goalId` is its id.
- A **sprint** is a period of fixed length with the tasks chosen for it. One can
  be open at a time. Ending it needs a decision for each unfinished task: carry
  it over, leave it on the board, or drop it (which archives it).

`GET /api/planning` returns all of it. Every change is an action of its own and
answers with the same document as `GET /api/planning`:

| Route | Body |
|---|---|
| `PATCH /api/planning/settings` | `goalCap` (default 3; going over it only warns), `sprintDays` (default 14), `dayHours` (default 6; also only warns), `workColumn` (default `doing`) |
| `POST /api/goals` | `title`, and optionally `kind` (`goal` or `vision`), `measure`, `parentId`, `state`, `targetDate`, `target`, `unit` |
| `PATCH /api/goals/{id}` | The fields to change; `null` clears one |
| `DELETE /api/goals/{id}` | |
| `POST /api/goals/{id}/log` | `date`, and an `amount` or a `note` |
| `DELETE /api/goals/{id}/log/{entry}` | |
| `POST /api/sprints` | `startDate`, `focus` |
| `PATCH /api/sprints/{id}` | `startDate`, `endDate`, `focus` |
| `POST /api/sprints/{id}/tasks` and `.../tasks/remove` | `{ "taskIds": ["..."] }` |
| `POST /api/sprints/{id}/end` | `decisions` (`carryOver`, `backlog` or `drop` by task id), `review`, `next` (a sprint to start) |

A request that breaks a rule changes nothing and gets `422` with a message that
can be shown to the user. The types are documented in
[`crates/types/src/planning.rs`](../types/src/planning.rs).

The server also records when each task enters and leaves a column, one JSON
object per line in `moves.jsonl`. Deleting the file loses the worked time, and
nothing else.

## Worked time

A task is worked on while it is in the column `workColumn`. Corrections made by
hand are stored in `worked.json`, apart from the history.

| Endpoint | Purpose |
| --- | --- |
| `GET /api/worked?start=&end=` | `{ "sessions": [{ "id", "taskId", "start", "end", "edited", "parts" }] }`, without an `end` while a task is still in the column |
| `POST /api/worked` | Adds worked time: `taskId`, `start` and `end` |
| `PATCH /api/worked/{id}` | Corrects `start` or `end` |
| `DELETE /api/worked/{id}` | Removes it |

Each hour counts only once, so when sessions overlap, `parts` says what counts of
each: `[{ "start", "end", "splitBetween" }]`. A task pauses, which leaves a gap,
for a short one that starts and ends within it: one that takes up to 30 minutes,
or less than a quarter of the time. Any other time is split evenly between the
tasks, so with a `splitBetween` of 2, half of it counts.

## Time blocks

A time block sets time aside for a task, or for something that isn't on the
board. It either has a start and an end, or is loose, such as "Saturday
afternoon". Blocks are stored in `blocks.json`. They stay when their task is
archived or deleted.

| Route | Body | Response |
|---|---|---|
| `GET /api/blocks?start=&end=` | | `{ "blocks": [...] }` for a period of at most 100 days |
| `POST /api/blocks` | `taskId` or `title`, `time`, optionally a `note`, `contextIds`, and `repeat` if it repeats | The new block |
| `PATCH /api/blocks/{id}` | `time`, `note`, `repeat`, and `title` or `contextIds` if it has no task | The changed block |
| `DELETE /api/blocks/{id}` | | |

`time` is `{ "kind": "fixed", "start", "end", "timeZone" }` with times such as
`2026-01-05T09:00:00-07:00`, or `{ "kind": "loose", "date", "part" }`, where
`part` is `any`, `morning`, `afternoon` or `evening`. In a URL, write the `+` of
a time zone as `%2B`.

`repeat` is `{ "days": ["mon", "wed"], "until": "2026-05-08" }`; `until` is
optional, and no days end the repeating. With `"weeks": 2` it is only every second
week, counted from the week of `time`, and weeks start on Monday.
`{ "days": [], "monthDay": 31 }` repeats each month on that day, or on the last day of shorter
months. The block keeps its local time when the
clocks change. `GET` returns it once for each time in the period, always with the
same `id`. To change or delete entries, add `?date=2026-01-05&scope=one` or
`scope=later` to the URL. `one` turns that entry into a block of its own; `later`
leaves the entries before it as they were.

### Focus

`GET /api/focus` says what is planned for now, so that every client can focus the
same swimlanes: `{ "contextIds": ["work"], "reasons": [{ "title", "end" }] }`. A
block for a task counts for the task's swimlane. Another block, such as "Work",
counts for the swimlanes in its `contextIds`. If several blocks run at once, the
swimlanes of all of them are in focus. Loose blocks never count, because they
have no set time. Browsers give the answer only to the web app, as with events.

## Google Calendar

The server can show events from Google Calendar next to your planned time. It
only reads them: it asks for no more than that, and never stores them on disk.

It uses a service account, a robot account with its own key. You share your
calendars with its address, so there is no sign-in that can expire.

1. In the [Google Cloud console](https://console.cloud.google.com/), create a
   project and turn on the **Google Calendar API**.
2. Under **IAM & Admin > Service Accounts**, create an account. It needs no
   roles. Under **Keys**, add a JSON key. Some organizations don't allow keys.
3. Move the downloaded file to the server, such as to
   `~/.config/tohdohboard/google-key.json`, and run `chmod 600` on it. Anyone who
   has the file can read the calendars, so keep it out of the repository.
4. In the settings of each calendar in Google Calendar, share it with the
   account's address (`...iam.gserviceaccount.com`) as **See event details**.
   A work or school administrator can prevent this. Copy the **Calendar ID** from the same page.
5. Add the key file and the ids to `config.toml`, and restart the server:

   ```toml
   [google]
   key_file = "~/.config/tohdohboard/google-key.json"
   calendars = ["you@example.com"]
   ```

`GET /api/events?start=&end=` returns `{ "connected", "events", "problems" }` for
a period of at most 100 days. `problems` has messages for the user about calendars
that couldn't be read. Events are read again after a minute, so a change in Google
takes about that long to show. Cancelled events, declined invitations and working
locations are left out. An event marked as private has no title unless you share
the calendar as **Make changes and see event details** or higher.

An event can focus swimlanes like a time block does (see [Focus](#focus)). Send
`PUT /api/events/lanes` with `{ "calendarId", "title", "contextIds" }`. It counts
for all events with that title in that calendar, whether they repeat or not, and
is stored in `blocks.json`; an empty list removes it. `GET /api/events` returns
the swimlanes of an event as its `contextIds`. All-day events never focus anything.

There is no authentication, so everyone who can reach the server can read these
events. Unlike the rest of the API, browsers don't give them to other websites,
only to the web app that this server delivers and to `npm run dev` on the same
computer.

## Documentation

The source is documented with Rustdoc, including private items. Build and open the docs with:

```bash
cargo doc -p tohdohboard-server --no-deps --document-private-items --open
```

## Security & Firewall Recommendations

TohdohBoard does not have built-in authentication. It is **highly recommended** to only run it within a trusted network like **Tailscale**.

To block public access while allowing Tailnet traffic (using `ufw`):
```bash
# Allow access specifically from the Tailscale interface.
# This must come first: ufw applies the first rule that matches.
sudo ufw allow in on tailscale0 to any port 3001
# Deny all other access to the API and web app
sudo ufw deny 3001
```

If you added the deny rule before, run `sudo ufw delete deny 3001` first.
Otherwise it stays ahead of the allow rule, because `ufw` skips rules that
already exist.

The rules only work while `ufw` is on. Check with `sudo ufw status`. If it is
inactive, turn it on, but allow SSH first if you connect that way, or you may
lock yourself out. `ufw` then blocks all other incoming connections by default,
so also allow any other services that this machine offers.

```bash
sudo ufw allow ssh
sudo ufw enable
```

## Persistent Setup (systemd)

For a stable and secure production setup, it is recommended to run the server as a `systemd` service.

### 1. Build the Binary and the Web App
You need a C compiler (`sudo apt install build-essential`), a recent stable Rust
from [rustup](https://rustup.rs) and Node.js 22.18 or newer. The Rust and Node.js
packages of Ubuntu 24.04 are too old.

First, compile the production-ready binary and build the web app:
```bash
cd tohdohboard
cargo build --release -p tohdohboard-server
(cd web && npm ci && npm run build)
```

If you have no `config.toml` yet, start from the example:
```bash
mkdir -p ~/.config/tohdohboard
cp -n crates/server/config.example.toml ~/.config/tohdohboard/config.toml
```

Then set `web_dir` in it as described under [Web app](#web-app).
Without it, the server delivers only the API and answers `404` at `/`. If you
only use the CLI, skip the web app.

### 2. Configure the Service
Create a service file at `/etc/systemd/system/tohdohboard-server.service`:

```ini
[Unit]
Description=TohdohBoard Backend Server
After=network.target

[Service]
Type=simple
User=your-username
# Replace with the actual absolute path to your clone of this repository
WorkingDirectory=/home/your-username/Applications/tohdohboard
# Point directly to the binary to avoid build overhead or permission issues
ExecStart=/home/your-username/Applications/tohdohboard/target/release/tohdohboard-server
Restart=always

# Security Hardening
ProtectSystem=full
ProtectHome=read-only
# Must exist, and must match data_dir if you changed it in config.toml
ReadWritePaths=/home/your-username/.tohdohboard
PrivateTmp=true
NoNewPrivileges=true

[Install]
WantedBy=multi-user.target
```

### 3. Permissions & Startup
Create the data directory if needed, and ensure your user owns it. The service
does not start without it:
```bash
mkdir -p ~/.tohdohboard
sudo chown -R your-username:your-username ~/.tohdohboard
```

If the server already runs another way, such as `pm2`, stop it first, because
only one process can use port 3001. For `pm2`, find its name with `pm2 list`, then
run `pm2 delete <name>` and `pm2 save`.

Enable and start the service, then check that it runs:
```bash
sudo systemctl daemon-reload
sudo systemctl enable tohdohboard-server
sudo systemctl start tohdohboard-server
systemctl status tohdohboard-server
```

If it failed, `sudo journalctl -u tohdohboard-server` shows why.

### 4. Updating
After updating the code with `git pull`, rebuild both parts and restart the server:
```bash
cargo build --release -p tohdohboard-server
(cd web && npm ci && npm run build)
sudo systemctl restart tohdohboard-server
```
