//! TohdohBoard backend: a small HTTP server that stores a task board.
//!
//! The web app and the CLI use this server as
//! their single source of truth. The board is one JSON document (`tasks`,
//! `contexts` and `columns`) that clients replace as a whole. The server keeps
//! it as untyped JSON so fields it does not know about survive a round trip.
//!
//! # Endpoints
//!
//! * `GET /api/data` returns the board document, after running the archive
//!   sweep ([`archive::sweep`]). Without a stored board it returns a default
//!   one ([`store::default_board`]). The `ETag` header is its [`version`].
//! * `PUT /api/data` replaces the board document. Tasks whose id is archived
//!   are dropped ([`archive::drop_archived`]). With `If-Match`, a save based on
//!   an outdated version is refused with `412`.
//! * `GET /api/archive` returns `{ "tasks": [...] }`, newest archived first.
//! * `POST /api/archive` and `POST /api/archive/restore` take
//!   `{ "taskIds": [...] }` and move those tasks into or out of the archive.
//! * `GET /api/planning` returns goals with their progress, sprints and
//!   settings. Each change to them is an action of its own, and answers with
//!   the same document: `PATCH /api/planning/settings`; `POST /api/goals`,
//!   `PATCH` and `DELETE /api/goals/{id}`, `POST /api/goals/{id}/log`,
//!   `DELETE /api/goals/{id}/log/{entry}`; `POST /api/sprints`,
//!   `PATCH /api/sprints/{id}`, `POST /api/sprints/{id}/tasks`,
//!   `.../tasks/remove` and `.../end`. Requests that break a rule get `422`
//!   with a message for the user.
//! * `GET /api/blocks?start=&end=` returns the time blocks of a period;
//!   `POST /api/blocks`, `PATCH` and `DELETE /api/blocks/{id}` change them.
//! * `GET /api/focus` returns the swimlanes that are planned for now.
//! * `GET /api/worked?start=&end=` returns when tasks were being worked on;
//!   `POST /api/worked`, `PATCH` and `DELETE /api/worked/{id}` correct that.
//! * `GET /api/events?start=&end=` returns the events of a period from the
//!   configured Google calendars. They are read-only and never stored.
//!   `PUT /api/events/lanes` sets which swimlanes they focus.
//!
//! There is no authentication, and CORS allows any origin, so run it only on a
//! trusted network such as a tailnet.
//!
//! # Modules
//!
//! * [`config`]: the TOML config file.
//! * [`store`]: atomic, per-board-locked file storage.
//! * [`archive`]: pure archive and sweep logic.
//! * [`planning`]: the rules for goals and sprints.
//! * [`blocks`]: the rules for time blocks.
//! * [`focus`]: which swimlanes time blocks and events put in focus.
//! * [`calendar`]: events from outside calendars, whatever their source.
//! * [`google`]: reading Google Calendar.
//! * [`moves`]: the history of task moves.
//! * [`work`]: the rules for worked time.
//! * [`version`]: board versions, to detect conflicting saves.
//! * [`routes`]: the HTTP handlers.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

pub mod archive;
pub mod blocks;
pub mod calendar;
pub mod config;
pub mod focus;
pub mod google;
pub mod moves;
pub mod planning;
pub mod routes;
pub mod store;
pub mod version;
pub mod work;

use std::sync::Arc;

pub use config::Config;
pub use routes::router;

/// State shared by all handlers.
#[derive(Debug, Clone)]
pub struct AppState {
    /// The loaded configuration.
    pub config: Arc<Config>,
    /// Per-board locks and handles.
    pub boards: Arc<store::Boards>,
    /// The connected calendars.
    pub calendar: Arc<calendar::Calendar>,
}

impl AppState {
    /// Creates the state for a configuration.
    pub fn new(config: Config) -> Self {
        Self {
            calendar: Arc::new(calendar::Calendar::new(config.google.as_ref())),
            config: Arc::new(config),
            boards: Arc::default(),
        }
    }
}
