//! HTTP handlers and the [`router`] that wires them up.

use axum::extract::{FromRequestParts, Path, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, delete, get, patch, post, put};
use axum::{Json, Router};
use chrono::Utc;
use serde_json::{Value, json};
use tohdohboard_types::{
    ArchivedCount, BlockChanges, BlocksData, EndSprint, GoalChanges, NewBlock,
    NewProgress, NewSprint, NewTaskRepeat, NewWork, PlanningData, RepeatsData, RestoredCount, SettingsChanges, SprintChanges,
    TaskIds, TimeBlock, WorkChanges, WorkedData,
};
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

use crate::AppState;
use crate::archive;
use crate::blocks::{self, Period, Selection};
use crate::moves::{self, Stay};
use crate::planning::{self, Planning, Refusal, Tasks};
use crate::repeats::{self, Repeats};
use crate::store::{Board, BoardFiles};
use crate::version;
use crate::work::{self, Corrections};

/// Builds the application: the API with CORS and request logging, plus the web
/// app if `web_dir` is set.
pub fn router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::PUT,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers(Any)
        .expose_headers([header::ETAG]);
    let web_dir = state.config.web_dir.clone();
    let api = Router::new()
        .route("/api/data", get(get_data).put(put_data))
        .route("/api/archive", get(get_archive).post(post_archive))
        .route("/api/archive/restore", post(post_restore))
        .route("/api/planning", get(get_planning))
        .route("/api/planning/settings", patch(patch_settings))
        .route("/api/goals", post(post_goal))
        .route("/api/goals/:id", patch(patch_goal).delete(delete_goal))
        .route("/api/goals/:id/log", post(post_progress))
        .route("/api/goals/:id/log/:entry", delete(delete_progress))
        .route("/api/sprints", post(post_sprint))
        .route("/api/sprints/:id", patch(patch_sprint))
        .route("/api/sprints/:id/tasks", post(post_sprint_tasks))
        .route("/api/sprints/:id/tasks/remove", post(post_sprint_tasks_remove))
        .route("/api/sprints/:id/end", post(post_sprint_end))
        .route("/api/blocks", get(get_blocks).post(post_block))
        .route("/api/blocks/:id", patch(patch_block).delete(delete_block))
        .route("/api/repeats", get(get_repeats))
        .route("/api/tasks/:id/repeat", put(put_repeat).delete(delete_repeat))
        .route("/api/worked", get(get_worked).post(post_worked))
        .route("/api/worked/:id", patch(patch_worked).delete(delete_worked))
        // Keeps mistyped API paths from being answered by the web app.
        .route("/api/*path", any(|| async { StatusCode::NOT_FOUND }))
        .layer(cors)
        .layer(middleware::from_fn(log_request))
        .with_state(state);
    match web_dir {
        Some(dir) => {
            let not_found = ServeFile::new(dir.join("404.html"));
            let files = ServeDir::new(dir).not_found_service(not_found);
            let web = Router::new()
                .fallback_service(files)
                .layer(middleware::from_fn(set_web_caching));
            api.fallback_service(web)
        }
        None => api,
    }
}

/// Lets browsers keep the web app's `_next/static` files, whose names change
/// with their contents, and makes them check for a new version of the rest.
/// Otherwise a browser could keep showing an old page after an update.
async fn set_web_caching(req: Request, next: Next) -> Response {
    let is_versioned = req.uri().path().starts_with("/_next/static/");
    let mut res = next.run(req).await;
    let value = if is_versioned && res.status().is_success() {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(value));
    res
}

/// Logs one line per API request to stderr: method, path, status, duration.
///
/// The query string is deliberately not logged.
async fn log_request(req: Request, next: Next) -> Response {
    let (method, path) = (req.method().clone(), req.uri().path().to_owned());
    let start = std::time::Instant::now();
    let res = next.run(req).await;
    eprintln!(
        "{method} {path} {} {}ms",
        res.status().as_u16(),
        start.elapsed().as_millis()
    );
    res
}

/// An error. A [`Refusal`] is answered with its text and `404` or `422`; anything
/// else is an internal error, answered with `500` and logged to stderr.
#[derive(Debug)]
pub struct AppError(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let Some(refusal) = self.0.downcast_ref::<Refusal>() {
            let status = match refusal {
                Refusal::NotFound(_) => StatusCode::NOT_FOUND,
                Refusal::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
            };
            return (status, format!("{refusal}\n")).into_response();
        }
        eprintln!("error: {:#}", self.0);
        (StatusCode::INTERNAL_SERVER_ERROR, "internal error\n").into_response()
    }
}

/// Every handler's board: the single board in `data_dir`.
#[axum::async_trait]
impl FromRequestParts<AppState> for Board {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        _parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(state.boards.board(state.config.data_dir.clone()))
    }
}

/// `GET /api/data`: runs the archive sweep, adds the cards of repeating tasks that
/// are due, then returns the board document.
///
/// A missing `data.json` yields the default board; an unreadable or corrupt
/// one yields `500` rather than a default board a client might save over it.
///
/// The `ETag` header is the version to send back as `If-Match` when saving.
async fn get_data(State(state): State<AppState>, board: Board) -> Result<Response, AppError> {
    let cfg = state.config.archive.clone();
    let doc = board
        .with_files(move |files| {
            let mut doc = files.read_board()?;
            let mut archived = files.read_archive()?;
            let report = archive::sweep(&mut doc, &mut archived, &cfg, Utc::now());
            if report.changed() {
                // Archive first: if we crash in between, the task is in both
                // files and the next sweep drops the board copy.
                files.write_archive(&archived)?;
                if report.dropped + report.archived > 0 {
                    files.write_board(&doc)?;
                }
                eprintln!(
                    "sweep: archived {}, deleted {}",
                    report.archived, report.deleted
                );
            }
            match add_due_cards(files, &cfg.done_column) {
                Ok(false) => Ok(doc),
                Ok(true) => files.read_board(),
                Err(e) => {
                    // The board is still good to work with.
                    eprintln!("error: could not add the cards of repeating tasks: {e:#}");
                    files.read_board()
                }
            }
        })
        .await?;
    Ok(([(header::ETAG, version::etag(&doc))], Json(doc)).into_response())
}

/// `PUT /api/data`: replaces the board document.
///
/// Tasks whose id is archived are dropped first, so a stale client cannot
/// resurrect them. The body must be a JSON object (else `422`); its contents,
/// including unknown fields, are stored otherwise unchanged.
///
/// With an `If-Match` header the board is only replaced if it is still at that
/// version; otherwise nothing is written and the answer is `412`. Without the
/// header the board is replaced unconditionally.
///
/// The response carries the new `ETag` only if the document was stored exactly
/// as sent. If archived tasks were dropped, the client's copy is out of date
/// and it has to load the board again.
async fn put_data(
    board: Board,
    headers: HeaderMap,
    Json(doc): Json<serde_json::Map<String, Value>>,
) -> Result<Response, AppError> {
    let mut doc = Value::Object(doc);
    let saved = board
        .with_files(move |files| {
            // Checked under the board lock, so no other save can slip in
            // between the comparison and the write.
            if headers.contains_key(header::IF_MATCH)
                && !version::if_match(&headers, &version::etag(&files.read_board()?))
            {
                return Ok(None);
            }
            let dropped = archive::drop_archived(&mut doc, &files.read_archive()?);
            files.write_board(&doc)?;
            if let Err(e) = update_templates(files, &doc) {
                eprintln!("error: could not update the repeating tasks: {e:#}");
            }
            Ok(Some((dropped == 0).then(|| version::etag(&doc))))
        })
        .await?;
    Ok(match saved {
        None => (
            StatusCode::PRECONDITION_FAILED,
            "the board has changed; reload it before saving\n",
        )
            .into_response(),
        Some(Some(etag)) => [(header::ETAG, etag)].into_response(),
        Some(None) => StatusCode::OK.into_response(),
    })
}

/// `GET /api/archive`: `{ "tasks": [...] }`, newest archived first.
async fn get_archive(board: Board) -> Result<Json<Value>, AppError> {
    let mut tasks = board.with_files(|files| files.read_archive()).await?;
    archive::sort_newest_first(&mut tasks);
    Ok(Json(json!({ "tasks": tasks })))
}

/// `POST /api/archive`: moves the given tasks off the board into the archive.
async fn post_archive(
    board: Board,
    Json(body): Json<TaskIds>,
) -> Result<Json<ArchivedCount>, AppError> {
    let count = board
        .with_files(move |files| {
            let mut doc = files.read_board()?;
            let mut archived = files.read_archive()?;
            let n = archive::archive_tasks(&mut doc, &mut archived, &body.task_ids, Utc::now());
            if n > 0 {
                files.write_archive(&archived)?;
                files.write_board(&doc)?;
            }
            Ok(n)
        })
        .await?;
    Ok(Json(ArchivedCount { archived: count }))
}

/// `POST /api/archive/restore`: moves the given tasks back onto the board.
async fn post_restore(
    board: Board,
    Json(body): Json<TaskIds>,
) -> Result<Json<RestoredCount>, AppError> {
    let count = board
        .with_files(move |files| {
            let mut doc = files.read_board()?;
            let mut archived = files.read_archive()?;
            let n = archive::restore_tasks(&mut doc, &mut archived, &body.task_ids, Utc::now());
            if n > 0 {
                // Board first: if we crash in between, the task stays archived.
                files.write_board(&doc)?;
                files.write_archive(&archived)?;
            }
            Ok(n)
        })
        .await?;
    Ok(Json(RestoredCount { restored: count }))
}

/// Runs `change` on the planning document and saves it. Every planning action
/// answers with the whole new overview, so clients never work out effects
/// themselves.
async fn change_planning<F>(
    state: AppState,
    board: Board,
    change: F,
) -> Result<Json<PlanningData>, AppError>
where
    F: FnOnce(&mut Planning, &Tasks) -> Result<(), Refusal> + Send + 'static,
{
    let done_column = state.config.archive.done_column.clone();
    let data = board
        .with_files(move |files| {
            let mut planning = files.read_planning()?;
            let tasks = read_tasks(files, &done_column)?;
            change(&mut planning, &tasks)?;
            files.write_planning(&planning)?;
            Ok(planning::overview(&planning, &tasks))
        })
        .await?;
    Ok(Json(data))
}

/// What planning needs to know about the stored tasks.
fn read_tasks(files: &BoardFiles, done_column: &str) -> anyhow::Result<Tasks> {
    Ok(Tasks::new(&files.read_board()?, &files.read_archive()?, done_column))
}

/// `GET /api/planning`: goals with their progress, sprints and settings.
async fn get_planning(
    State(state): State<AppState>,
    board: Board,
) -> Result<Json<PlanningData>, AppError> {
    let done_column = state.config.archive.done_column.clone();
    let data = board
        .with_files(move |files| {
            let tasks = read_tasks(files, &done_column)?;
            Ok(planning::overview(&files.read_planning()?, &tasks))
        })
        .await?;
    Ok(Json(data))
}

/// `PATCH /api/planning/settings`: changes the goal cap or the sprint length.
async fn patch_settings(
    State(state): State<AppState>,
    board: Board,
    Json(body): Json<SettingsChanges>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, |p, _| planning::change_settings(p, body)).await
}

/// `POST /api/goals`: creates a vision, a goal or a smaller goal.
async fn post_goal(
    State(state): State<AppState>,
    board: Board,
    Json(body): Json<GoalChanges>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, |p, _| planning::add_goal(p, body, Utc::now())).await
}

/// `PATCH /api/goals/{id}`: changes the given fields of a goal.
async fn patch_goal(
    State(state): State<AppState>,
    board: Board,
    Path(id): Path<String>,
    Json(body): Json<GoalChanges>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, move |p, _| planning::change_goal(p, &id, body, Utc::now())).await
}

/// `DELETE /api/goals/{id}`: deletes a goal that has no smaller goals.
async fn delete_goal(
    State(state): State<AppState>,
    board: Board,
    Path(id): Path<String>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, move |p, _| planning::delete_goal(p, &id)).await
}

/// `POST /api/goals/{id}/log`: logs progress.
async fn post_progress(
    State(state): State<AppState>,
    board: Board,
    Path(id): Path<String>,
    Json(body): Json<NewProgress>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, move |p, _| planning::log_progress(p, &id, body, Utc::now())).await
}

/// `DELETE /api/goals/{id}/log/{entry}`: removes a log entry.
async fn delete_progress(
    State(state): State<AppState>,
    board: Board,
    Path((id, entry)): Path<(String, String)>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, move |p, _| {
        planning::delete_progress(p, &id, &entry, Utc::now())
    })
    .await
}

/// `POST /api/sprints`: starts a sprint, if none is open.
async fn post_sprint(
    State(state): State<AppState>,
    board: Board,
    Json(body): Json<NewSprint>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, |p, _| planning::start_sprint(p, body)).await
}

/// `PATCH /api/sprints/{id}`: changes the open sprint's dates or focus.
async fn patch_sprint(
    State(state): State<AppState>,
    board: Board,
    Path(id): Path<String>,
    Json(body): Json<SprintChanges>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, move |p, _| planning::change_sprint(p, &id, body)).await
}

/// `POST /api/sprints/{id}/tasks`: puts tasks into the open sprint.
async fn post_sprint_tasks(
    State(state): State<AppState>,
    board: Board,
    Path(id): Path<String>,
    Json(body): Json<TaskIds>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, move |p, tasks| {
        planning::add_to_sprint(p, &id, &body.task_ids, tasks, Utc::now())
    })
    .await
}

/// `POST /api/sprints/{id}/tasks/remove`: takes tasks out of the open sprint.
async fn post_sprint_tasks_remove(
    State(state): State<AppState>,
    board: Board,
    Path(id): Path<String>,
    Json(body): Json<TaskIds>,
) -> Result<Json<PlanningData>, AppError> {
    change_planning(state, board, move |p, _| {
        planning::remove_from_sprint(p, &id, &body.task_ids)
    })
    .await
}

/// `POST /api/sprints/{id}/end`: ends the open sprint, archives the tasks that
/// were given up, and starts the next sprint if asked to.
///
/// The board may change, so clients have to load it again.
async fn post_sprint_end(
    State(state): State<AppState>,
    board: Board,
    Path(id): Path<String>,
    Json(body): Json<EndSprint>,
) -> Result<Json<PlanningData>, AppError> {
    let done_column = state.config.archive.done_column.clone();
    let data = board
        .with_files(move |files| {
            let now = Utc::now();
            let mut planning = files.read_planning()?;
            let mut doc = files.read_board()?;
            let mut archived = files.read_archive()?;
            let tasks = Tasks::new(&doc, &archived, &done_column);
            let dropped = planning::end_sprint(&mut planning, &id, body, &tasks, now)?;
            // The sprint last: if we crash in between, it is still open, and
            // ending it again finds the archived tasks already dropped.
            if archive::archive_tasks(&mut doc, &mut archived, &dropped, now) > 0 {
                files.write_archive(&archived)?;
                files.write_board(&doc)?;
            }
            files.write_planning(&planning)?;
            let tasks = Tasks::new(&doc, &archived, &done_column);
            Ok(planning::overview(&planning, &tasks))
        })
        .await?;
    Ok(Json(data))
}

/// `GET /api/blocks?start=&end=`: the time blocks of a period.
async fn get_blocks(
    board: Board,
    Query(period): Query<Period>,
) -> Result<Json<BlocksData>, AppError> {
    let period = period.parse()?;
    let stored = board.with_files(|files| files.read_blocks()).await?;
    let blocks = blocks::within(stored.blocks, &period);
    Ok(Json(BlocksData { blocks }))
}

/// Takes over changes to repeating tasks for their next cards.
fn update_templates(files: &BoardFiles, doc: &Value) -> anyhow::Result<()> {
    let mut repeats = files.read_repeats()?;
    if repeats::update_templates(&mut repeats, doc) {
        files.write_repeats(&repeats)?;
    }
    Ok(())
}

/// Adds the cards of repeating tasks that are due. Returns whether there were any.
///
/// The repeats are written last: if we crash before that, the same cards are
/// found again the next time, and only what is missing is added.
fn add_due_cards(files: &BoardFiles, done_column: &str) -> anyhow::Result<bool> {
    let mut repeats = files.read_repeats()?;
    if repeats.series.is_empty() {
        return Ok(false);
    }
    let now = Utc::now();
    let mut doc = files.read_board()?;
    let before = repeats.series.len();
    let cards = repeats::add_due(&mut repeats, &mut doc, done_column, now);
    if !cards.is_empty() {
        let mut planning = files.read_planning()?;
        let mut blocks = files.read_blocks()?;
        let mut is_planned = false;
        let mut has_blocks = false;
        for card in &cards {
            is_planned |= planning::follow_in_sprint(&mut planning, &card.old_id, &card.id, now);
            has_blocks |= blocks::hand_over(&mut blocks, &card.old_id, &card.id, card.today, now);
        }
        files.write_board(&doc)?;
        if is_planned {
            files.write_planning(&planning)?;
        }
        if has_blocks {
            files.write_blocks(&blocks)?;
        }
    }
    if !cards.is_empty() || repeats.series.len() != before {
        files.write_repeats(&repeats)?;
    }
    Ok(!cards.is_empty())
}

/// `GET /api/repeats`: the tasks that come back as a new card. Adds the cards
/// that are due first, so the board may be newer than the client's.
async fn get_repeats(State(state): State<AppState>, board: Board) -> Result<Json<RepeatsData>, AppError> {
    let done_column = state.config.archive.done_column.clone();
    let data = board
        .with_files(move |files| {
            add_due_cards(files, &done_column)?;
            Ok(repeats::overview(&files.read_repeats()?))
        })
        .await?;
    Ok(Json(data))
}

/// Runs `change` on the repeating tasks and saves them. Answers with all of them.
async fn change_repeats(
    board: Board,
    change: impl FnOnce(&mut Repeats, &Value) -> Result<(), Refusal> + Send + 'static,
) -> Result<Json<RepeatsData>, AppError> {
    let data = board
        .with_files(move |files| {
            let mut repeats = files.read_repeats()?;
            change(&mut repeats, &files.read_board()?)?;
            files.write_repeats(&repeats)?;
            Ok(repeats::overview(&repeats))
        })
        .await?;
    Ok(Json(data))
}

/// `PUT /api/tasks/{id}/repeat`: makes a task come back as a new card, or changes
/// when it does.
async fn put_repeat(
    board: Board,
    Path(id): Path<String>,
    Json(body): Json<NewTaskRepeat>,
) -> Result<Json<RepeatsData>, AppError> {
    change_repeats(board, move |repeats, doc| repeats::set(repeats, &id, body, doc, Utc::now())).await
}

/// `DELETE /api/tasks/{id}/repeat`: no more new cards. The task stays.
async fn delete_repeat(board: Board, Path(id): Path<String>) -> Result<Json<RepeatsData>, AppError> {
    change_repeats(board, move |repeats, _| {
        repeats::stop(repeats, &id);
        Ok(())
    })
    .await
}

/// `GET /api/worked?start=&end=`: when tasks were worked on.
async fn get_worked(
    board: Board,
    Query(period): Query<Period>,
) -> Result<Json<WorkedData>, AppError> {
    let period = period.parse()?;
    let (recorded, corrections) =
        board.with_files(|files| Ok((recorded_work(files)?, files.read_corrections()?))).await?;
    let sessions = work::within(&recorded, &corrections, &period, Utc::now());
    Ok(Json(WorkedData { sessions }))
}

/// `POST /api/worked`: adds worked time that wasn't recorded.
async fn post_worked(board: Board, Json(body): Json<NewWork>) -> Result<StatusCode, AppError> {
    correct_work(board, move |files, corrections, recorded| {
        Ok(work::add(corrections, recorded, &body, &files.read_board()?, Utc::now())?)
    })
    .await
}

/// `PATCH /api/worked/{id}`: corrects worked time.
async fn patch_worked(
    board: Board,
    Path(id): Path<String>,
    Json(body): Json<WorkChanges>,
) -> Result<StatusCode, AppError> {
    correct_work(board, move |_, corrections, recorded| {
        Ok(work::change(corrections, recorded, &id, &body, Utc::now())?)
    })
    .await
}

/// `DELETE /api/worked/{id}`: the task was not worked on then.
async fn delete_worked(board: Board, Path(id): Path<String>) -> Result<StatusCode, AppError> {
    correct_work(board, move |_, corrections, recorded| Ok(work::delete(corrections, recorded, &id)?)).await
}

/// Changes the corrections. A change to one session can change what counts of
/// others, so there is no single session to answer with.
async fn correct_work(
    board: Board,
    change: impl FnOnce(&BoardFiles, &mut Corrections, &[Stay]) -> anyhow::Result<()> + Send + 'static,
) -> Result<StatusCode, AppError> {
    board
        .with_files(move |files| {
            let mut corrections = files.read_corrections()?;
            change(files, &mut corrections, &recorded_work(files)?)?;
            files.write_corrections(&corrections)
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// When tasks were in the column for work.
fn recorded_work(files: &BoardFiles) -> anyhow::Result<Vec<Stay>> {
    let column = files.read_planning()?.settings.work_column;
    Ok(moves::stays(&files.read_moves()?, &column))
}

/// `POST /api/blocks`: sets time aside. Answers with the new block.
async fn post_block(
    board: Board,
    Json(body): Json<NewBlock>,
) -> Result<Json<TimeBlock>, AppError> {
    let block = board
        .with_files(move |files| {
            let mut stored = files.read_blocks()?;
            let block = blocks::add(&mut stored, body, &files.read_board()?, Utc::now())?;
            files.write_blocks(&stored)?;
            Ok(block)
        })
        .await?;
    Ok(Json(block))
}

/// `PATCH /api/blocks/{id}`: moves or renames a block. Answers with the block.
/// `?date=&scope=` says which entries of a repeating one.
async fn patch_block(
    board: Board,
    Path(id): Path<String>,
    Query(selection): Query<Selection>,
    Json(body): Json<BlockChanges>,
) -> Result<Json<TimeBlock>, AppError> {
    let block = board
        .with_files(move |files| {
            let mut stored = files.read_blocks()?;
            let block = blocks::change(&mut stored, &id, &selection, body, Utc::now())?;
            files.write_blocks(&stored)?;
            Ok(block)
        })
        .await?;
    Ok(Json(block))
}

/// `DELETE /api/blocks/{id}`: deletes a block, or the entries of a repeating one
/// that `?date=&scope=` says. Its task stays.
async fn delete_block(
    board: Board,
    Path(id): Path<String>,
    Query(selection): Query<Selection>,
) -> Result<StatusCode, AppError> {
    board
        .with_files(move |files| {
            let mut stored = files.read_blocks()?;
            blocks::delete(&mut stored, &id, &selection, Utc::now())?;
            files.write_blocks(&stored)
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
