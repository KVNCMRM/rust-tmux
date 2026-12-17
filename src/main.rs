//! rust-tmux: a terminal multiplexer with tmux-style windows, splits and a
//! `Ctrl-b` prefix. Runs on macOS, Linux and Windows (ConPTY).

mod app;
mod keys;
mod layout;
mod pane;
mod ui;
mod workspace;

use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;
use ratatui::layout::Rect;

fn main() -> Result<()> {
    let mut terminal = ratatui::init();
    let result = run(&mut terminal);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal) -> Result<()> {
    let size = terminal.size()?;
    let mut app = app::App::new(Rect::new(0, 0, size.width, size.height))?;

    loop {
        app.drain_events();
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if app.should_quit {
            break;
        }

        if event::poll(Duration::from_millis(16))? {
            match event::read()? {
                // Windows reports Press and Repeat; Release must be ignored to avoid double input.
                Event::Key(key) if key.kind != KeyEventKind::Release => app.handle_key(key),
                Event::Resize(w, h) => app.set_term_area(Rect::new(0, 0, w, h)),
                _ => {}
            }
        }
    }
    Ok(())
}
