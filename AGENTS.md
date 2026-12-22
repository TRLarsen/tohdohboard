# TohdohBoard

- `crates/types`: the data that the server, CLI and web app exchange. `crates/server`: Rust/Axum server, the single source of truth. `crates/cli`: the `tohdoh` command. `web`: Next.js app, built to static files that the server delivers (`web_dir`), so features that need a Node.js server don't work; read `web/AGENTS.md` before changing it.
- `web/src/types/index.ts` is generated. After changing `crates/types`, run `UPDATE_TYPES=1 cargo test -p tohdohboard-types` and commit the result; a test fails if you forget. The server stores the board as untyped JSON.
- Clients save the whole board. Always keep fields you don't know about, and send the board's version (`If-Match`), or you will erase someone's data.
- `cargo fmt` is not applied to the existing code. Don't reformat files as part of another change.
- Merging to `main` publishes a release, and servers set up with `deploy/tohdoh_deploy.py` install it within minutes. Keep `main` deployable, and keep new versions able to read existing board files.

## Direction

The server should own all data and rules. `crates/types` holds only data types and API requests, no rules. New features get their own API actions instead of whole-board saves.

## Checks

Run what applies before you finish:

```bash
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cd web && npm run lint && npm test && npm run build
python3 -m unittest discover -s deploy   # from the top directory
```
