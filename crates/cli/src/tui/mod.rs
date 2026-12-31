//! `tohdoh tui`: the board as a full-screen app.
//!
//! * [`server`]: loads from the server and changes things there, on a thread of
//!   its own.
//! * [`change`]: what can be changed, and how it fits on a board that has changed
//!   elsewhere.
//! * [`form`]: the form for a task.
//! * [`app`]: the state of the app and what the keys do. Knows no terminal and
//!   no network, so it can be tested.
//! * [`board`] and [`day`]: the two views.
//! * [`draw`]: the frame around them.
//! * this module: the terminal and the main loop.
//!
//! The main loop waits for [`Event`]s, which come from a thread that reads the
//! keyboard and from the one that talks to the server.

mod app;
mod board;
mod change;
mod day;
mod draw;
mod form;
mod server;
#[cfg(test)]
mod tests;

use crate::storage::Storage;
use anyhow::{Context, Result};
use app::App;
use chrono::Local;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, DisableBracketedPaste, DisableFocusChange, EnableBracketedPaste, EnableFocusChange, KeyEventKind};
use ratatui::crossterm::execute;
use server::Reply;
use std::io::stdout;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

/// How often changes made elsewhere are picked up. They are also when the
/// terminal gets the focus.
const REFRESH: Duration = Duration::from_secs(60);

/// How often the time is updated on the screen.
const TICK: Duration = Duration::from_secs(10);

enum Event {
    Terminal(event::Event),
    Server(Box<Reply>),
}

impl From<Reply> for Event {
    fn from(reply: Reply) -> Self {
        Self::Server(Box::new(reply))
    }
}

/// Runs the app until the user quits. The caller has checked that the server can
/// be reached, so that a wrong address is an ordinary error.
///
/// # Errors
///
/// Fails if this isn't a terminal, or if it can't be read or drawn on.
/// Later problems with the server are shown in the app.
pub fn run(storage: &Storage) -> Result<()> {
    let (events_in, events) = channel();
    let (requests, inbox) = channel();
    let mut terminal = ratatui::try_init().context("The app needs a terminal")?;
    let _restore = Restore;
    execute!(stdout(), EnableFocusChange, EnableBracketedPaste)?;

    let (storage, replies) = (storage.clone(), events_in.clone());
    thread::spawn(move || server::work(&storage, &inbox, &replies));
    thread::spawn(move || {
        while let Ok(event) = event::read() {
            if events_in.send(Event::Terminal(event)).is_err() {
                return;
            }
        }
    });
    main_loop(&mut terminal, App::new(requests, Local::now()), &events)
}

/// Gives the terminal back as it was, also after a panic.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(stdout(), DisableFocusChange, DisableBracketedPaste);
        ratatui::restore();
    }
}

fn main_loop(terminal: &mut DefaultTerminal, mut app: App, events: &Receiver<Event>) -> Result<()> {
    let mut refreshed = Instant::now();
    app.load();
    while !app.is_over() {
        terminal.draw(|frame| draw::draw(frame, &app))?;
        match events.recv_timeout(TICK) {
            Ok(Event::Terminal(event::Event::Key(key))) if key.kind != KeyEventKind::Release => app.on_key(key),
            Ok(Event::Terminal(event::Event::Paste(text))) => app.on_paste(&text),
            Ok(Event::Terminal(event::Event::FocusGained)) => app.load(),
            Ok(Event::Terminal(_)) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Event::Server(reply)) => app.on_reply(*reply),
            Err(RecvTimeoutError::Disconnected) => break,
        }
        app.set_now(Local::now());
        if refreshed.elapsed() >= REFRESH {
            refreshed = Instant::now();
            app.load();
        }
    }
    Ok(())
}
