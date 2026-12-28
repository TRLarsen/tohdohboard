# TohdohBoard

A minimalist, self-hosted Kanban board. Swimlanes are contexts (work, school, projects) and columns are statuses (to do, doing, done). The same board can be used from a browser or a terminal.

| Part | Directory | What it is |
|---|---|---|
| Server | [`crates/server`](crates/server) | Rust and Axum. Stores the board as JSON files; serves the API and the web app on port 3001 |
| Types | [`crates/types`](crates/types) | Rust. The data the other three exchange; the web app's TypeScript types are generated from it |
| CLI | [`crates/cli`](crates/cli) | Rust. The `tohdoh` command |
| Web app | [`web`](web) | Next.js and TypeScript. The board in a browser, built to plain files that the server delivers |

There is no built-in authentication. Run it only on a trusted network such as Tailscale; see the [server README](crates/server#security--firewall-recommendations).

## Getting started

Needs a recent stable Rust (`rustup`) and Node.js 22.18 or newer. In one terminal, start the server:

```bash
cargo run -p tohdohboard-server
```

In another, start the web app in development mode and open <http://localhost:3000>:

```bash
cd web
npm ci
npm run dev
```

For everyday use, build the web app and let the server deliver it on port 3001, so only one process runs. See the [server README](crates/server#web-app).

To run it on a server that updates itself after every merge, see [`deploy`](deploy).

Install the CLI and point it at the server:

```bash
cargo install --path crates/cli
export TOHDOH_URL="http://localhost:3001/api/data"
tohdoh list
```

Each part's README covers configuration and permanent setup.

## Checks

Every pull request runs these:

```bash
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cd web && npm run lint && npm test && npm run build
python3 -m unittest discover -s deploy   # from the top directory
```

## History

This repository combines `tohdohboard-backend`, `tohdohboard-cli` and `tohdohboard-web`, with their history. Older pull requests are in those repositories.
