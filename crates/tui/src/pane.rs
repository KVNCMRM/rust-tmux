//! One terminal pane: a shared-core PTY plus a VT emulator holding its screen.

use std::num::NonZeroU16;
use std::sync::mpsc::Sender;

use anyhow::Result;
use rust_tmux_core::layout::PaneId;
use rust_tmux_core::pty::Pty;

/// Events sent from PTY callbacks to the UI loop.
#[derive(Debug)]
pub enum PaneEvent {
    Output(PaneId, Vec<u8>),
    Exited(PaneId),
}

const SCROLLBACK_LINES: usize = 2000;

pub struct Pane {
    pty: Pty,
    parser: vt100::Parser,
}

impl Pane {
    pub fn spawn(id: PaneId, rows: u16, cols: u16, events: Sender<PaneEvent>) -> Result<Self> {
        let output_tx = events.clone();
        let pty = Pty::spawn_shell(
            rows,
            cols,
            move |bytes| {
                let _ = output_tx.send(PaneEvent::Output(id, bytes.to_vec()));
            },
            move || {
                let _ = events.send(PaneEvent::Exited(id));
            },
        )?;
        Ok(Self {
            pty,
            parser: vt100::Parser::new(to_nz(rows), to_nz(cols), SCROLLBACK_LINES),
        })
    }

    /// Feed raw bytes from the child into the terminal emulator.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
    }

    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// Send keyboard input to the child.
    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.pty.write(bytes)
    }

    /// Resize the PTY and the emulator screen together.
    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<()> {
        let before = self.pty.size();
        self.pty.resize(rows, cols)?;
        if self.pty.size() != before {
            self.parser.set_size(to_nz(rows), to_nz(cols));
        }
        Ok(())
    }
}

/// The emulator requires non-zero dimensions; callers clamp to at least 1.
fn to_nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).expect("clamped to at least 1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fed_bytes_appear_on_screen() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut pane = Pane::spawn(1, 5, 40, tx).unwrap();
        pane.feed(b"hello from pane");
        assert!(pane.screen().contents().contains("hello from pane"));
    }
}
