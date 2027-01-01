//! Application state: ties the pure workspace model to live PTY panes and key handling.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use anyhow::Result;
use crossterm::event::KeyEvent;
use rust_tmux_core::layout::Rect;

use crate::keys::{Command, Input, Keymap, encode_key};
use rust_tmux_core::layout::{PaneId, SplitAxis, content_rect, has_room_for_split};
use crate::pane::{Pane, PaneEvent};
use rust_tmux_core::workspace::Workspace;

const STATUS_ROWS: u16 = 1;
const DEFAULT_ROWS: u16 = 24;
const DEFAULT_COLS: u16 = 80;

pub struct App {
    pub workspace: Workspace,
    pub panes: HashMap<PaneId, Pane>,
    pub status: String,
    pub should_quit: bool,
    keymap: Keymap,
    tx: Sender<PaneEvent>,
    rx: Receiver<PaneEvent>,
    term_area: Rect,
}

impl App {
    pub fn new(term_area: Rect) -> Result<Self> {
        let (tx, rx) = channel();
        let mut app = Self {
            workspace: Workspace::new(),
            panes: HashMap::new(),
            status: String::new(),
            should_quit: false,
            keymap: Keymap::default(),
            tx,
            rx,
            term_area,
        };
        let id = app.workspace.add_window(shell_name());
        app.spawn(id)?;
        app.sync_sizes();
        Ok(app)
    }

    pub fn prefix_pending(&self) -> bool {
        self.keymap.prefix_pending()
    }

    /// Area available to panes (everything above the status bar).
    pub fn main_area(&self) -> Rect {
        Rect::new(
            self.term_area.x,
            self.term_area.y,
            self.term_area.width,
            self.term_area.height.saturating_sub(STATUS_ROWS),
        )
    }

    pub fn set_term_area(&mut self, area: Rect) {
        self.term_area = area;
        self.sync_sizes();
    }

    fn spawn(&mut self, id: PaneId) -> Result<()> {
        let pane = Pane::spawn(id, DEFAULT_ROWS, DEFAULT_COLS, self.tx.clone())?;
        self.panes.insert(id, pane);
        Ok(())
    }

    /// Resize every pane (in every window) to match its on-screen rectangle.
    pub fn sync_sizes(&mut self) {
        let main = self.main_area();
        for win in &self.workspace.windows {
            for (id, rect) in win.tree.rects(main) {
                let inner = content_rect(rect);
                if let Some(pane) = self.panes.get_mut(&id)
                    && let Err(e) = pane.resize(inner.height, inner.width) {
                        self.status = format!("resize failed: {e:#}");
                    }
            }
        }
    }

    /// Process all pending PTY output and exit notifications.
    pub fn drain_events(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(PaneEvent::Output(id, bytes)) => {
                    if let Some(pane) = self.panes.get_mut(&id) {
                        pane.feed(&bytes);
                    }
                }
                Ok(PaneEvent::Exited(id)) => self.close_pane(id),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        match self.keymap.feed(key) {
            Input::Forward(k) => self.send_to_active(&encode_key(k)),
            Input::Command(cmd) => self.run_command(cmd),
            Input::Ignore => {}
        }
    }

    fn send_to_active(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let Some(id) = self.workspace.active_pane() else {
            return;
        };
        if let Some(pane) = self.panes.get_mut(&id)
            && let Err(e) = pane.write(bytes) {
                self.status = format!("write failed: {e}");
            }
    }

    pub fn run_command(&mut self, cmd: Command) {
        self.status.clear();
        let result = match cmd {
            Command::SplitLeftRight => self.split(SplitAxis::LeftRight),
            Command::SplitTopBottom => self.split(SplitAxis::TopBottom),
            Command::NewWindow => self.new_window(),
            Command::NextWindow => {
                self.workspace.next_window();
                Ok(())
            }
            Command::PrevWindow => {
                self.workspace.prev_window();
                Ok(())
            }
            Command::SelectWindow(n) => {
                self.workspace.select_window(n);
                Ok(())
            }
            Command::NextPane => {
                self.workspace.focus_next_pane();
                Ok(())
            }
            Command::KillPane => {
                if let Some(id) = self.workspace.active_pane() {
                    self.close_pane(id);
                }
                Ok(())
            }
            Command::Quit => {
                self.should_quit = true;
                Ok(())
            }
        };
        if let Err(e) = result {
            self.status = format!("{e:#}");
        }
        self.sync_sizes();
    }

    fn split(&mut self, axis: SplitAxis) -> Result<()> {
        let main = self.main_area();
        let Some(active) = self.workspace.active_pane() else {
            return Ok(());
        };
        let active_rect = self
            .workspace
            .current_window()
            .and_then(|w| w.tree.rects(main).into_iter().find(|(id, _)| *id == active))
            .map(|(_, r)| r);
        match active_rect {
            Some(r) if has_room_for_split(r, axis) => {}
            _ => {
                self.status = "no space for a new pane".into();
                return Ok(());
            }
        }

        let Some(new) = self.workspace.split_active(axis) else {
            return Ok(());
        };
        if let Err(e) = self.spawn(new) {
            self.workspace.close_pane(new);
            return Err(e);
        }
        Ok(())
    }

    fn new_window(&mut self) -> Result<()> {
        let id = self.workspace.add_window(shell_name());
        if let Err(e) = self.spawn(id) {
            self.workspace.close_pane(id);
            return Err(e);
        }
        Ok(())
    }

    fn close_pane(&mut self, id: PaneId) {
        // Dropping the pane kills its child process if it is still running.
        self.panes.remove(&id);
        self.workspace.close_pane(id);
        if self.workspace.is_empty() {
            self.should_quit = true;
        }
        self.sync_sizes();
    }
}

/// Name for new windows: the basename of the user's shell.
fn shell_name() -> String {
    std::env::var("SHELL")
        .or_else(|_| std::env::var("COMSPEC"))
        .ok()
        .and_then(|p| {
            Path::new(&p)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "shell".into())
}
