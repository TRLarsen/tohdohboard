// Generated from crates/types. Do not edit; run: UPDATE_TYPES=1 cargo test -p tohdohboard-types

/**
 * A single task (a card on the board).
 *
 * A task sits in one `Context` (swimlane, by id) and one `Column` (status,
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
 * Id of the `Column` the task is in (for example `todo`), not its display name.
 */
status: string, 
/**
 * Id of the `Context` (swimlane) the task belongs to (for example `work`).
 */
contextId: string, 
/**
 * When the task was created, as stored; written as RFC 3339 UTC.
 */
createdAt: string, 
/**
 * When the task was last changed, as stored; written as RFC 3339 UTC.
 */
updatedAt: string, 
/**
 * Optional due date, a calendar date written as `YYYY-MM-DD` and kept
 * exactly as stored. Omitted when unset.
 */
dueDate?: string, 
/**
 * Optional time on `dueDate`, as local time written as `HH:MM`. Without it,
 * the task is due at the end of the day. Means nothing without `dueDate`.
 */
dueTime?: string, 
/**
 * Optional day the task is planned to start, stored like `dueDate`.
 */
startDate?: string, 
/**
 * Optional time on `startDate`, stored like `dueTime`. Without it, the task
 * starts at the beginning of the day.
 */
startTime?: string, 
/**
 * Id of the `Goal` the task works towards. The goal may no longer exist.
 */
goalId?: string, };

/**
 * A context (swimlane): a horizontal grouping of tasks such as "Work".
 */
export type Context = { 
/**
 * Stable identifier referenced by a task's `contextId`. Created contexts use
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
 * Stable identifier referenced by a task's `status`. Created columns use the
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
 * A task that has been moved to the archive: a `Task` plus when that happened.
 *
 * The task fields sit at the top level next to `archivedAt`.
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
 * Id of the `Column` the task is in (for example `todo`), not its display name.
 */
status: string, 
/**
 * Id of the `Context` (swimlane) the task belongs to (for example `work`).
 */
contextId: string, 
/**
 * When the task was created, as stored; written as RFC 3339 UTC.
 */
createdAt: string, 
/**
 * When the task was last changed, as stored; written as RFC 3339 UTC.
 */
updatedAt: string, 
/**
 * Optional due date, a calendar date written as `YYYY-MM-DD` and kept
 * exactly as stored. Omitted when unset.
 */
dueDate?: string, 
/**
 * Optional time on `dueDate`, as local time written as `HH:MM`. Without it,
 * the task is due at the end of the day. Means nothing without `dueDate`.
 */
dueTime?: string, 
/**
 * Optional day the task is planned to start, stored like `dueDate`.
 */
startDate?: string, 
/**
 * Optional time on `startDate`, stored like `dueTime`. Without it, the task
 * starts at the beginning of the day.
 */
startTime?: string, 
/**
 * Id of the `Goal` the task works towards. The goal may no longer exist.
 */
goalId?: string, };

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

/**
 * How far ahead an entry of the goal list looks.
 */
export type GoalKind = "vision" | "goal";

/**
 * Where a goal stands.
 */
export type GoalState = "active" | "later" | "done" | "dropped";

/**
 * One entry in a goal's progress log.
 */
export type ProgressEntry = { 
/**
 * Unique identifier, given by the server.
 */
id: string, 
/**
 * The day it happened, as `YYYY-MM-DD`.
 */
date: string, 
/**
 * How much was added towards the goal's `target`. Negative to correct an
 * earlier entry.
 */
amount?: number, 
/**
 * What was done; may be empty.
 */
note: string, };

/**
 * A vision, a goal, or a smaller goal inside another goal.
 */
export type Goal = { 
/**
 * Unique identifier, given by the server. A task's `goalId` refers to it.
 */
id: string, 
/**
 * Whether this is a vision or a goal.
 */
kind: GoalKind, 
/**
 * Short name; for a vision, the whole statement.
 */
title: string, 
/**
 * How to tell that the goal is reached; may be empty.
 */
measure: string, 
/**
 * The vision or goal that this one is part of.
 */
parentId?: string, 
/**
 * Where the goal stands.
 */
state: GoalState, 
/**
 * When it should be reached, as `YYYY-MM-DD`.
 */
targetDate?: string, 
/**
 * For goals that are counted: the number to reach, such as 60 homes.
 */
target?: number, 
/**
 * What `target` counts, such as `homes`; may be empty.
 */
unit: string, 
/**
 * Logged progress, oldest day first.
 */
log: Array<ProgressEntry>, 
/**
 * When the goal was created (RFC 3339 UTC).
 */
createdAt: string, 
/**
 * When the goal was last changed (RFC 3339 UTC).
 */
updatedAt: string, 
/**
 * When the goal became done or dropped (RFC 3339 UTC).
 */
closedAt?: string, };

/**
 * What became of a task when its sprint ended.
 */
export type SprintOutcome = "done" | "carriedOver" | "backlog" | "dropped";

/**
 * A task's place in a sprint.
 */
export type SprintTask = { 
/**
 * Id of the task.
 */
taskId: string, 
/**
 * When it joined the sprint (RFC 3339 UTC).
 */
addedAt: string, 
/**
 * Set when the sprint ends.
 */
outcome?: SprintOutcome, };

/**
 * A fixed period with the tasks chosen for it. At most one is open at a time.
 */
export type Sprint = { 
/**
 * Unique identifier, given by the server.
 */
id: string, 
/**
 * First day, as `YYYY-MM-DD`.
 */
startDate: string, 
/**
 * Last day, as `YYYY-MM-DD`.
 */
endDate: string, 
/**
 * What the sprint is mainly about; may be empty.
 */
focus: string, 
/**
 * The tasks in the sprint, in the order they joined.
 */
tasks: Array<SprintTask>, 
/**
 * Notes from the review at the end; may be empty.
 */
review: string, 
/**
 * When the sprint was ended (RFC 3339 UTC). Unset while it is open.
 */
endedAt?: string, };

/**
 * Planning preferences.
 */
export type PlanningSettings = { 
/**
 * How many goals to have active at once. Going over it only shows a warning.
 */
goalCap: number, 
/**
 * Length of a new sprint in days.
 */
sprintDays: number, 
/**
 * How many hours to plan in a day at most. Going over it only shows a warning.
 */
dayHours: number, 
/**
 * Id of the column whose tasks are being worked on.
 */
workColumn: string, };

/**
 * What a goal's progress is measured in.
 */
export type ProgressBy = "count" | "goals" | "tasks";

/**
 * How far along a goal is, worked out by the server.
 */
export type Progress = { 
/**
 * What `done` and `total` count.
 */
by: ProgressBy, 
/**
 * How much is finished.
 */
done: number, 
/**
 * How much there is; 0 if nothing has been linked yet.
 */
total: number, };

/**
 * A goal with its progress.
 */
export type GoalStatus = { 
/**
 * How far along it is. Unset for visions.
 */
progress?: Progress, 
/**
 * Unique identifier, given by the server. A task's `goalId` refers to it.
 */
id: string, 
/**
 * Whether this is a vision or a goal.
 */
kind: GoalKind, 
/**
 * Short name; for a vision, the whole statement.
 */
title: string, 
/**
 * How to tell that the goal is reached; may be empty.
 */
measure: string, 
/**
 * The vision or goal that this one is part of.
 */
parentId?: string, 
/**
 * Where the goal stands.
 */
state: GoalState, 
/**
 * When it should be reached, as `YYYY-MM-DD`.
 */
targetDate?: string, 
/**
 * For goals that are counted: the number to reach, such as 60 homes.
 */
target?: number, 
/**
 * What `target` counts, such as `homes`; may be empty.
 */
unit: string, 
/**
 * Logged progress, oldest day first.
 */
log: Array<ProgressEntry>, 
/**
 * When the goal was created (RFC 3339 UTC).
 */
createdAt: string, 
/**
 * When the goal was last changed (RFC 3339 UTC).
 */
updatedAt: string, 
/**
 * When the goal became done or dropped (RFC 3339 UTC).
 */
closedAt?: string, };

/**
 * The open sprint, with what the server worked out about its tasks.
 */
export type OpenSprint = { 
/**
 * How many of its tasks are finished, including archived ones.
 */
doneCount: number, 
/**
 * Ids of its tasks that are on the board and not finished. Ending the
 * sprint needs a decision for each of them.
 */
unfinished: Array<string>, 
/**
 * How many earlier sprints carried a task over, by task id. Tasks that
 * were never carried over are left out.
 */
carried: { [key in string]: number }, 
/**
 * Unique identifier, given by the server.
 */
id: string, 
/**
 * First day, as `YYYY-MM-DD`.
 */
startDate: string, 
/**
 * Last day, as `YYYY-MM-DD`.
 */
endDate: string, 
/**
 * What the sprint is mainly about; may be empty.
 */
focus: string, 
/**
 * The tasks in the sprint, in the order they joined.
 */
tasks: Array<SprintTask>, 
/**
 * Notes from the review at the end; may be empty.
 */
review: string, 
/**
 * When the sprint was ended (RFC 3339 UTC). Unset while it is open.
 */
endedAt?: string, };

/**
 * Reply to `GET /api/planning`, and to every action that changes a goal, a
 * sprint or the settings.
 */
export type PlanningData = { 
/**
 * Planning preferences.
 */
settings: PlanningSettings, 
/**
 * All visions and goals, soonest target date first.
 */
goals: Array<GoalStatus>, 
/**
 * The sprint in progress.
 */
sprint?: OpenSprint, 
/**
 * Sprints that have ended, latest first.
 */
pastSprints: Array<Sprint>, 
/**
 * Whether more goals are active than `settings.goalCap`.
 */
overGoalCap: boolean, };

/**
 * Body of `POST /api/goals` (which needs a `title`) and `PATCH
 * /api/goals/{id}`. Fields that are left out stay as they are; `null` clears
 * a field.
 */
export type GoalChanges = { 
/**
 * See `Goal`. Can only be chosen when creating.
 */
kind?: GoalKind, 
/**
 * See `Goal`.
 */
title?: string, 
/**
 * See `Goal`.
 */
measure?: string, 
/**
 * See `Goal`.
 */
parentId?: string | null, 
/**
 * See `Goal`.
 */
state?: GoalState, 
/**
 * See `Goal`.
 */
targetDate?: string | null, 
/**
 * See `Goal`.
 */
target?: number | null, 
/**
 * See `Goal`.
 */
unit?: string, };

/**
 * Body of `POST /api/goals/{id}/log`. Needs an amount or a note.
 */
export type NewProgress = { 
/**
 * See `ProgressEntry`.
 */
date: string, 
/**
 * See `ProgressEntry`.
 */
amount?: number, 
/**
 * See `ProgressEntry`.
 */
note: string, };

/**
 * Body of `POST /api/sprints`. The length comes from the settings.
 */
export type NewSprint = { 
/**
 * See `Sprint`.
 */
startDate: string, 
/**
 * See `Sprint`.
 */
focus: string, };

/**
 * Body of `PATCH /api/sprints/{id}`. Fields that are left out stay as they are.
 */
export type SprintChanges = { 
/**
 * See `Sprint`.
 */
startDate?: string, 
/**
 * See `Sprint`.
 */
endDate?: string, 
/**
 * See `Sprint`.
 */
focus?: string, };

/**
 * What to do with a task that isn't finished when its sprint ends.
 */
export type SprintDecision = "carryOver" | "backlog" | "drop";

/**
 * Body of `POST /api/sprints/{id}/end`.
 */
export type EndSprint = { 
/**
 * What to do with each unfinished task, by task id.
 */
decisions: { [key in string]: SprintDecision }, 
/**
 * Notes from the review.
 */
review: string, 
/**
 * The sprint to start next. Needed to carry tasks over.
 */
next?: NewSprint, };

/**
 * Body of `PATCH /api/planning/settings`. Fields that are left out stay as
 * they are.
 */
export type SettingsChanges = { 
/**
 * See `PlanningSettings`.
 */
goalCap?: number, 
/**
 * See `PlanningSettings`.
 */
sprintDays?: number, 
/**
 * See `PlanningSettings`.
 */
dayHours?: number, 
/**
 * See `PlanningSettings`.
 */
workColumn?: string, };

/**
 * An event read from a connected calendar. TohdohBoard never changes these.
 */
export type CalendarEvent = { 
/**
 * Identifier, unique together with `calendarId`.
 */
id: string, 
/**
 * Which calendar it is from.
 */
calendarId: string, 
/**
 * Shared by all repeats of a recurring event.
 */
seriesId?: string, 
/**
 * Title; empty if the event has none, or if the calendar shares only when
 * its owner is busy.
 */
title: string, 
/**
 * Whether it takes whole days. Then `start` and `end` are dates.
 */
allDay: boolean, 
/**
 * When it starts: RFC 3339 with an offset, or `YYYY-MM-DD`.
 */
start: string, 
/**
 * When it is over, in the same form. The last day of an all-day event is
 * the day before.
 */
end: string, 
/**
 * The swimlanes to focus while it runs, as set by `PUT /api/events/lanes`.
 */
contextIds?: Array<string>, };

/**
 * Reply to `GET /api/events`.
 */
export type EventsData = { 
/**
 * Whether a calendar is set up in the server's configuration.
 */
connected: boolean, 
/**
 * The events in the period, one calendar after the other, each earliest first.
 */
events: Array<CalendarEvent>, 
/**
 * Messages for the user about calendars that couldn't be read. Their
 * events are missing or out of date.
 */
problems: Array<string>, };

/**
 * A part of a day, for plans without a fixed time.
 */
export type DayPart = "any" | "morning" | "afternoon" | "evening";

/**
 * When a time block is.
 */
export type BlockTime = { "kind": "fixed", 
/**
 * Start, as RFC 3339 with an offset.
 */
start: string, 
/**
 * End, as RFC 3339 with an offset.
 */
end: string, 
/**
 * The time zone it was planned in, such as `America/Denver`.
 */
timeZone: string, } | { "kind": "loose", 
/**
 * The day, as `YYYY-MM-DD`.
 */
date: string, 
/**
 * The part of the day.
 */
part: DayPart, };

/**
 * A day of the week.
 */
export type Weekday = "mon" | "tue" | "wed" | "thu" | "fri" | "sat" | "sun";

/**
 * On which days a time block repeats: on days of the week, or once a month. It
 * keeps its local time when the clocks change.
 */
export type Repeat = { 
/**
 * The days of the week; none if it repeats each month. In a request, no days
 * and no `monthDay` mean that it doesn't repeat.
 */
days: Array<Weekday>, 
/**
 * With 2, it is on those days only every second week, counted from the week
 * of the first entry, or in a request, of `time`. Weeks start on Monday. Left out if it is every week.
 */
weeks?: number, 
/**
 * The day of each month, from 1 to 31. In a month without that day, it is
 * on the last one.
 */
monthDay?: number, 
/**
 * The last day it can be on, as `YYYY-MM-DD`. Without it, it goes on.
 */
until?: string, };

/**
 * Which entries of a repeating time block a change is for.
 */
export type RepeatScope = "one" | "later";

/**
 * Time set aside for a task, or for something that isn't on the board. A task
 * can have several.
 */
export type TimeBlock = { 
/**
 * Unique identifier, given by the server.
 */
id: string, 
/**
 * The task it is for. The task may have been archived or deleted since.
 */
taskId?: string, 
/**
 * What it is for. With a `taskId`, the task's title when the block was made.
 */
title: string, 
/**
 * What to do in this block, such as "Write the introduction"; may be empty.
 */
note?: string, 
/**
 * The swimlanes to focus while it runs, for a block such as "Work" that
 * isn't for a task. They may have been deleted since. A block for a task
 * focuses the swimlane of the task.
 */
contextIds?: Array<string>, 
/**
 * When it is. For a repeating block that is stored, the first time; in the
 * reply to `GET /api/blocks`, one of the times in the period.
 */
time: BlockTime, 
/**
 * Set if it repeats.
 */
repeat?: Repeat, 
/**
 * Days on which it doesn't repeat, as `YYYY-MM-DD`: that entry was deleted
 * or changed on its own.
 */
skipped?: Array<string>, 
/**
 * When the block was created (RFC 3339 UTC).
 */
createdAt: string, 
/**
 * When the block was last changed (RFC 3339 UTC).
 */
updatedAt: string, };

/**
 * Reply to `GET /api/blocks`.
 */
export type BlocksData = { 
/**
 * The blocks in the period, in the order they were created. A repeating
 * block is there once for each time, always with the same `id`.
 */
blocks: Array<TimeBlock>, };

/**
 * Something planned for now that focuses swimlanes.
 */
export type FocusReason = { 
/**
 * The title of the task or the time block.
 */
title: string, 
/**
 * When it is over, as RFC 3339 with an offset.
 */
end: string, };

/**
 * Reply to `GET /api/focus`: what to concentrate on now, according to the time
 * blocks. Blocks without a fixed time don't count.
 */
export type FocusData = { 
/**
 * The swimlanes of everything that is planned for now, in the order of the
 * board. Empty if nothing is.
 */
contextIds: Array<string>, 
/**
 * Why they are in focus, first the one that is over first.
 */
reasons: Array<FocusReason>, };

/**
 * Body of `PUT /api/events/lanes`: the swimlanes to focus while events with
 * this title run, such as each "Work" in a calendar.
 */
export type EventLanes = { 
/**
 * The `calendarId` of the events.
 */
calendarId: string, 
/**
 * The title of the events. Capital letters don't matter.
 */
title: string, 
/**
 * Ids of the swimlanes. They have to be on the board. None means that the
 * events don't focus anything.
 */
contextIds: Array<string>, };

/**
 * Body of `POST /api/blocks`. Needs a `taskId` or a `title`.
 */
export type NewBlock = { 
/**
 * The task it is for. It has to be on the board.
 */
taskId?: string, 
/**
 * What it is for. Ignored if there is a `taskId`.
 */
title?: string, 
/**
 * See `TimeBlock`.
 */
note?: string, 
/**
 * See `TimeBlock`. They have to be on the board. Ignored if there is a
 * `taskId`.
 */
contextIds?: Array<string>, 
/**
 * When it is.
 */
time: BlockTime, 
/**
 * On which days it repeats. It starts on the first of them that isn't
 * before `time`.
 */
repeat?: Repeat, };

/**
 * Body of `PATCH /api/blocks/{id}`. Fields that are left out stay as they are.
 */
export type BlockChanges = { 
/**
 * See `TimeBlock`. Can't be changed on a block for a task.
 */
title?: string, 
/**
 * See `TimeBlock`.
 */
note?: string, 
/**
 * See `TimeBlock`. They have to be on the board, and can't be set on a
 * block for a task.
 */
contextIds?: Array<string>, 
/**
 * See `TimeBlock`.
 */
time?: BlockTime, 
/**
 * On which days it repeats from now on. If it is left out and `time` moves
 * to another day of the week, the block repeats on that day instead.
 */
repeat?: Repeat, };

/**
 * A part of a worked session that counts as worked.
 */
export type WorkPart = { 
/**
 * When it starts (RFC 3339 UTC).
 */
start: string, 
/**
 * When it ends (RFC 3339 UTC).
 */
end: string, 
/**
 * How many tasks were worked on at once. The time is split evenly between
 * them, so that half of it counts if this is 2.
 */
splitBetween: number, };

/**
 * A time during which a task was worked on: when it was in the column for work
 * (`workColumn` in `PlanningSettings`), unless that was corrected by hand.
 */
export type WorkSession = { 
/**
 * Unique identifier, given by the server. Stays the same when the session
 * is corrected.
 */
id: string, 
/**
 * Id of the task.
 */
taskId: string, 
/**
 * When it started (RFC 3339 UTC).
 */
start: string, 
/**
 * When it ended (RFC 3339 UTC). Missing while it goes on.
 */
end?: string, 
/**
 * Whether it was corrected or added by hand.
 */
edited: boolean, 
/**
 * What counts of it, until now if it goes on. A gap is a pause for a short
 * task.
 */
parts: Array<WorkPart>, };

/**
 * Reply to `GET /api/worked`.
 */
export type WorkedData = { 
/**
 * The sessions that are at least partly in the period, in the order in
 * which they started. Their start and end can be outside it.
 */
sessions: Array<WorkSession>, };

/**
 * Body of `POST /api/worked`: worked time that wasn't recorded.
 */
export type NewWork = { 
/**
 * Id of the task. It has to be on the board.
 */
taskId: string, 
/**
 * Start, as RFC 3339 with an offset.
 */
start: string, 
/**
 * End, as RFC 3339 with an offset.
 */
end: string, };

/**
 * Body of `PATCH /api/worked/{id}`. Fields that are left out stay as they are,
 * so a session that goes on still does if only its start is corrected.
 */
export type WorkChanges = { 
/**
 * Start, as RFC 3339 with an offset.
 */
start?: string, 
/**
 * End, as RFC 3339 with an offset.
 */
end?: string, };
