//! `tohdohboard-server`: loads the config and serves the API and,
//! if configured, the web app.
//!
//! See the library crate docs for the endpoints and `config.example.toml` for
//! the configuration file.

use anyhow::{Context, Result};
use tohdohboard_server::{AppState, Config, config, router};

/// Loads the config, binds the listen address and serves until killed.
#[tokio::main]
async fn main() -> Result<()> {
    let (path, explicit) = config::config_path()?;
    let (config, found) = Config::load(&path, explicit)?;
    let status = if found {
        "loaded"
    } else {
        "not found, using defaults"
    };
    eprintln!("config: {} ({status})", path.display());
    eprintln!("data dir: {}", config.data_dir.display());

    match &config.web_dir {
        // Not an error: the CLI only needs the API.
        Some(dir) if !dir.join("index.html").is_file() => eprintln!(
            "warning: no web app in {}; build it with `npm run build` in web/",
            dir.display()
        ),
        Some(dir) => eprintln!("web app: {}", dir.display()),
        None => eprintln!("web app: not served (web_dir is not set)"),
    }

    let listener = tokio::net::TcpListener::bind(config.bind)
        .await
        .with_context(|| format!("cannot listen on {}", config.bind))?;
    eprintln!("listening on {}", config.bind);
    axum::serve(listener, router(AppState::new(config))).await?;
    Ok(())
}
