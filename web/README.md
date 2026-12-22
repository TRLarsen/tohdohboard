# TohdohBoard Web

A minimalist 2D Kanban board for task management, built with Next.js (App Router), TypeScript, Tailwind CSS, and dnd-kit.

## Overview
TohdohBoard is a flexible task management tool that organizes tasks into both Swimlanes (Contexts) and Columns (Statuses), creating a 2D matrix.

## Collapsing Swimlanes

Click the arrow next to a swimlane's name to collapse it. Collapsed swimlanes are remembered per device, not on the board.

## Archiving Tasks

- **Archive** in a swimlane's Done column archives that swimlane's done tasks. A single task can be archived from its dialog.
- The **Archive** button at the top lists archived tasks and restores them.
- The backend also archives done tasks automatically after a while. Configure that under `[archive]` in its `config.toml`.
- The bulk button appears on the column with the id `done`, the backend's default. If you change `done_column` in the backend, archive tasks from their dialog instead.

## Due Dates

A task can have an optional due date, set in its dialog. The card shows it as a small badge, which turns red once the date has passed unless the task is in the `done` column.

## Running the Web App

Install the dependencies and run the development server from this directory (`web/`):

```bash
npm ci
npm run dev
```

Open [http://localhost:3000](http://localhost:3000) with your browser to see the result.

## Network & Tailnet Access

The web app is configured to dynamically connect to the TohdohBoard backend at your server's current IP address (port 3001).

To access the web app from other devices in your Tailnet:
1. Ensure the **TohdohBoard [server](../crates/server)** is running on your server.
2. Ensure you have the **Next.js app** running (`npm run dev`).
3. Access the board via your server's Tailscale hostname: `http://<tailscale-hostname>:3000`.

## Editing on Several Devices

The board refreshes when you return to its tab or window.

If the board was changed on another device since you loaded it, the app loads the latest board and reapplies your change to it. Only if both devices changed the same task (or both changed the swimlanes, or the columns) is your change not saved; the app then says so and shows the latest version. This needs a backend that sends board versions; with an older one, the last save wins.

## Security Notice

TohdohBoard lacks built-in authentication. Access should be restricted to your **Tailscale** network. If your server is exposed to the internet, ensure your firewall (e.g., `ufw`) blocks public access to port 3000 and only allows it via the `tailscale0` interface.

## Deployment

For a persistent web setup, run the build version with a process manager like `pm2`:
```bash
npm run build
pm2 start npm --name "tohdoh-web" -- start
```
