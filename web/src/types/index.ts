// Generated from crates/types. Do not edit; run: UPDATE_TYPES=1 cargo test -p tohdohboard-types

/**
 * A single task (a card on the board).
 *
 * A task sits in one [`Context`] (swimlane, by id) and one [`Column`] (status,
 * by id). Neither reference is validated on load.
 */
export type Task = { 
/**
 * Unique identifier, kept exactly as stored (new tasks get a UUID v4).
 */
id: string, 
/**
 * Short, one-line summary.
 */
title: string, 
/**
 * Free-form details; empty string when none were given or the field is missing.
 */
description: string, 
/**
 * Id of the [`Column`] the task is in (for example `todo`), not its display name.
 */
status: string, 
/**
 * Id of the [`Context`] (swimlane) the task belongs to (for example `work`).
 *
 * Serialized as `contextId`.
 */
contextId: string, 
/**
 * When the task was created, as stored; written as RFC 3339 UTC.
 * Serialized as `createdAt`.
 */
createdAt: string, 
/**
 * When the task was last changed, as stored; written as RFC 3339 UTC.
 * Serialized as `updatedAt`.
 */
updatedAt: string, 
/**
 * Optional due date, a calendar date written as `YYYY-MM-DD` and kept
 * exactly as stored. Serialized as `dueDate`; omitted when unset.
 */
dueDate?: string, };

/**
 * A context (swimlane): a horizontal grouping of tasks such as "Work".
 */
export type Context = { 
/**
 * Stable identifier referenced by [`Task::context_id`]. Created contexts use
 * the lowercased name with spaces replaced by `-`.
 */
id: string, 
/**
 * Display name.
 */
name: string, 
/**
 * Sort key: contexts are ordered by ascending position.
 */
position?: number, };

/**
 * A column (status) of the board, such as "To Do".
 */
export type Column = { 
/**
 * Stable identifier referenced by [`Task::status`]. Created columns use the
 * lowercased name with spaces replaced by `-`.
 */
id: string, 
/**
 * Display name.
 */
name: string, 
/**
 * Sort key: columns are ordered by ascending position.
 */
position?: number, };

/**
 * The whole board document, as in `GET` and `PUT /api/data`. Always loaded and
 * saved as a unit.
 */
export type TohdohBoardData = { 
/**
 * All tasks, in insertion order.
 */
tasks: Array<Task>, 
/**
 * All contexts (swimlanes).
 */
contexts: Array<Context>, 
/**
 * All columns (statuses).
 */
columns: Array<Column>, };

/**
 * A task that has been moved to the archive: a [`Task`] plus when that happened.
 *
 * This is the element type of the server's `GET /api/archive`; the task fields sit at the top level next to
 * `archivedAt`.
 */
export type ArchivedTask = { 
/**
 * When the task was archived, as stored (written as RFC 3339 UTC).
 */
archivedAt: string, 
/**
 * Unique identifier, kept exactly as stored (new tasks get a UUID v4).
 */
id: string, 
/**
 * Short, one-line summary.
 */
title: string, 
/**
 * Free-form details; empty string when none were given or the field is missing.
 */
description: string, 
/**
 * Id of the [`Column`] the task is in (for example `todo`), not its display name.
 */
status: string, 
/**
 * Id of the [`Context`] (swimlane) the task belongs to (for example `work`).
 *
 * Serialized as `contextId`.
 */
contextId: string, 
/**
 * When the task was created, as stored; written as RFC 3339 UTC.
 * Serialized as `createdAt`.
 */
createdAt: string, 
/**
 * When the task was last changed, as stored; written as RFC 3339 UTC.
 * Serialized as `updatedAt`.
 */
updatedAt: string, 
/**
 * Optional due date, a calendar date written as `YYYY-MM-DD` and kept
 * exactly as stored. Serialized as `dueDate`; omitted when unset.
 */
dueDate?: string, };

/**
 * The archive document: `{ "tasks": [ArchivedTask] }`, the reply to `GET /api/archive`.
 */
export type ArchiveData = { 
/**
 * Archived tasks, newest archived first.
 */
tasks: Array<ArchivedTask>, };

/**
 * Body of `POST /api/archive` and `POST /api/archive/restore`.
 */
export type TaskIds = { 
/**
 * Ids of the tasks to move. Unknown ids are ignored.
 */
taskIds: Array<string>, };

/**
 * Reply to `POST /api/archive`.
 */
export type ArchivedCount = { 
/**
 * How many tasks were moved to the archive.
 */
archived: number, };

/**
 * Reply to `POST /api/archive/restore`.
 */
export type RestoredCount = { 
/**
 * How many tasks were moved back to the board.
 */
restored: number, };
