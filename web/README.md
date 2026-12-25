# TohdohBoard Web

A minimalist 2D Kanban board for task management, built with Next.js (App Router), TypeScript, Tailwind CSS, and dnd-kit.

## Overview
TohdohBoard is a flexible task management tool that organizes tasks into both Swimlanes (Contexts) and Columns (Statuses), creating a 2D matrix.

## Collapsing Swimlanes

Click the arrow next to a swimlane's name to collapse it. Collapsed swimlanes are remembered per device, not on the board.

## Focus

While something in the calendar runs, the board shows what it is about: its swimlanes are unfolded and the others folded, and goals without unfinished tasks in them are faded.

- An entry for a task focuses the swimlane of the task. For another entry, such as "Work", choose the swimlanes in its dialog. Without any, it focuses nothing.
- An event from Google Calendar can focus swimlanes too: click it in the calendar and choose them. That counts for every event with the same name in that calendar, and is stored by TohdohBoard only.
- If several entries run at once, the swimlanes of all of them are in focus. Entries without a set time and events that take whole days don't count.
- A line above the board says what runs and until when. Clear **Focus on …** there to see everything as usual; this device remembers that until you turn it on again.
- You can still fold and unfold swimlanes meanwhile. When the focus changes or ends, they go back to how they were.

## Archiving Tasks

- **Archive** in a swimlane's Done column archives that swimlane's done tasks. A single task can be archived from its dialog.
- The **Archive** button at the top lists archived tasks and restores them.
- The backend also archives done tasks automatically after a while. Configure that under `[archive]` in its `config.toml`.
- The bulk button appears on the column with the id `done`, the backend's default. If you change `done_column` in the backend, archive tasks from their dialog instead.

## Due Dates

A task can have an optional due date, set in its dialog. The card shows it as a small badge, which turns red once the deadline has passed unless the task is in the `done` column.

A start date can be set too, for planning. It isn't shown on the card. Both can have a time of day, to the minute. Without one, a task starts at the beginning of its start date and is due at the end of its due date.

## Goals

Goals are pinned above the board.

- A **vision** is one sentence about where you want to be in a year or more.
- A **goal** takes about one to three months. Click it to log progress, split it into smaller goals and see its tasks. Link a task to a goal in the task's dialog.
- Progress counts towards a number if the goal has one (14 of 60 homes), else the smaller goals that are done, else the linked tasks that are done.
- Set a goal's state to **Later** to take it off the board without losing it.

With more than three active goals the app suggests setting one aside. The settings button next to the goals changes that number, the length of a sprint, the hours to plan per day and the column for work.

## Sprints

A sprint is a fixed period, two weeks by default, with the tasks you choose for it.

- The round arrow on a card adds the task to the sprint or takes it out. **Only this sprint** hides all other tasks on this device.
- **End sprint** asks what to do with each unfinished task: carry it over, put it back on the board, or drop it. Dropped tasks go to the archive. A card shows how often it was carried over.

## Calendar

**Calendar** at the top shows time instead of the board, as a timing diagram: time runs from left to right, and each task has a line of its own. Choose a day, three days, the work week, the week, the sprint or the month.

- The line of a task runs from its start date to its deadline, with a mark at each. A side without a date has no mark. After the deadline the line is dashed and red.
- Dashed boxes are planned time, and filled ones are worked time: the time the task was in the Doing column. Another column can be chosen in the settings, and work after the deadline is red.
- When you work on several tasks at once, the time is split evenly between them. With up to three days, the box is then lower: at half the height, half of the time counts. A short task within a long one pauses the long one instead: one that takes up to 30 minutes, or less than a quarter of the time.
- With up to three days, planned time is above the line and worked time below it. The longer views group tasks by swimlane and goal. At first only the swimlane of the task you are working on and those in [focus](#focus) are unfolded, or the one with the most tasks if there are none. Click any swimlane to fold or unfold it, or use **Expand all**.
- The hours from 8 AM to 8 PM are shown, and more if something is planned or done outside them. **All 24 hours** shows the rest.

To move through time, use **Previous** and **Next**, or the left and right arrow keys. They move by what the view shows: a day, three days, a week, a sprint or a month. The work week moves to the next work week. **Today** goes back.

To change when a task starts or is due:

- Click its name, or the pencil in the list, and type the dates. Each can have a time, to the minute.
- Or drag the mark at that end of its line. The start can't pass the deadline.
- A mark with a time moves by time in every view. A mark without one is for the whole day: in the views of a week or more it moves by whole days, and in the shorter ones it gets a time. Drag it to the edge of a day there to make it a whole day again.

Dragging moves in steps, which are longer where there is less room. On a wide screen:

| View | Marks with a time | Planned time |
| --- | --- | --- |
| Day, three days | 15 minutes | 15 minutes |
| Work week, week | 30 minutes | 30 minutes |
| Sprint | an hour | an hour |
| Month | two hours | whole days |

Hold Shift while dragging for finer steps. In the day view that is almost every minute; in the longer views a pixel is several minutes, so type exact times. In the month, planned time still moves by whole days.

To plan time:

- Drag a task from the list into the diagram, or click it to type the times. A task can have several entries, and moving them doesn't change the task.
- Click a free place, or drag over it, to plan something there. On a task's line it is for that task; elsewhere it doesn't have to be for a task.
- Entries that aren't tasks, such as a class, are in the row **Other plans** and shaded behind the tasks.
- An entry without a fixed time, such as "Saturday afternoon", fills that part of the day.
- Drag an entry to move it, drag its right edge to change its length, and click it for the rest, such as exact times.
- An entry can repeat every week or every 2 weeks on the days you choose, or every month on the same date, until a last day if you set one. In months without that date, it is on the last day. When you change or remove a repeating entry, choose whether that is for this one only or also for the later ones.
- Views of up to a week show the hours planned for tasks each day. Above six hours the app suggests leaving some room.

Events from Google Calendar can be shown too, once the server is [set up for it](../crates/server/README.md#google-calendar). They have their own row, **Google Calendar**, and with up to three days, events with a time are also shaded behind the tasks. Click one to see when it is. They can only be changed in Google Calendar, and a change there shows here after a minute or two. They don't count towards the planned hours. Long events such as a night's sleep don't stretch the hours shown; if one can't be seen, a line above the diagram names it.

To correct worked time, use a view of up to three days:

- Click a filled box to change its start or end, or to remove it. For a card that was left in Doing overnight, set the end to when you stopped.
- Click or drag over a free place below a task's line to add time that wasn't recorded. **Plan time** has a button for this too.

On a phone, tap a task in the list to plan it; dragging scrolls the list. The calendar uses the time zone of your device.

## Running the Web App

For everyday use, the server delivers the web app; see [Deployment](#deployment). While changing the app, install the dependencies and run the development server from this directory (`web/`):

```bash
npm ci
npm run dev
```

Open [http://localhost:3000](http://localhost:3000) with your browser to see the result. It uses the board of the TohdohBoard server on port 3001 of the same machine, so start that too.

## Network & Tailnet Access

Once the server delivers the web app, open `http://<tailscale-hostname>:3001` on any device in your Tailnet.

## Editing on Several Devices

The board refreshes when you return to its tab or window.

If the board was changed on another device since you loaded it, the app loads the latest board and reapplies your change to it. Only if both devices changed the same task (or both changed the swimlanes, or the columns) is your change not saved; the app then says so and shows the latest version. This needs a backend that sends board versions; with an older one, the last save wins.

## Security Notice

TohdohBoard lacks built-in authentication. Access should be restricted to your **Tailscale** network. If your server is exposed to the internet, ensure your firewall (e.g., `ufw`) blocks public access to port 3001 and only allows it via the `tailscale0` interface.

## Deployment

Build the app into `web/out`:

```bash
npm ci
npm run build
```

Then set `web_dir` to that directory in the [server's configuration](../crates/server#web-app) and restart the server. After later builds, reloading the page is enough. There is no separate web process: if you ran one before (for example `pm2` on port 3000), remove it.
