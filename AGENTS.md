# TohdohBoard

- `crates/server`: Rust/Axum server, the single source of truth. `crates/cli`: the `tohdoh` command. `web`: Next.js app; read `web/AGENTS.md` before changing it.
- The board format is currently defined in both `crates/cli/src/models.rs` and `web/src/types/index.ts`, and the server stores it as untyped JSON. Change them together, in one pull request.
- Clients save the whole board. Always keep fields you don't know about, and send the board's version (`If-Match`), or you will erase someone's data.
- `cargo fmt` is not applied to the existing code. Don't reformat files as part of another change.

## Direction

The server should own all data and rules. A `crates/types` library will hold only data types and API requests, used by the server and CLI, with the web app's TypeScript types generated from it. New features get their own API actions instead of whole-board saves.

## Checks

Run what applies before you finish:

```bash
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cd web && npm run lint && npm test && npm run build
```
