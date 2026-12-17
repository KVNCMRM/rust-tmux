//! One terminal pane: a PTY-backed child process plus a VT emulator holding its screen.

use std::io::{ErrorKind, Read, Write};
use std::num::NonZeroU16;
use std::sync::mpsc::Sender;
use std::thread;

use anyhow::{Context, Result};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::layout::PaneId;

/// Events sent from PTY reader threads to the UI loop.
#[derive(Debug)]
pub enum PaneEvent {
    Output(PaneId, Vec<u8>),
    Exited(PaneId),
}

const SCROLLBACK_LINES: usize = 2000;

/// The emulator requires non-zero dimensions; callers clamp to at least 1.
fn to_nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).expect("clamped to at least 1")
}

pub struct Pane {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    parser: vt100::Parser,
    rows: u16,
    cols: u16,
}

impl Pane {
    /// Spawn the user's default shell in a new PTY.
    pub fn spawn(id: PaneId, rows: u16, cols: u16, events: Sender<PaneEvent>) -> Result<Self> {
        Self::spawn_command(id, rows, cols, CommandBuilder::new_default_prog(), events)
    }

    pub fn spawn_command(
        id: PaneId,
        rows: u16,
        cols: u16,
        mut cmd: CommandBuilder,
        events: Sender<PaneEvent>,
    ) -> Result<Self> {
        let rows = rows.max(1);
        let cols = cols.max(1);
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("failed to open a pseudo-terminal")?;

        cmd.env("TERM", "xterm-256color");
        let child = pair
            .slave
            .spawn_command(cmd)
            .context("failed to start the shell")?;
        // The slave must be closed in this process so EOF arrives when the child exits.
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .context("failed to clone PTY reader")?;
        let writer = pair
            .master
            .take_writer()
            .context("failed to take PTY writer")?;

        thread::Builder::new()
            .name(format!("pty-reader-{id}"))
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if events
                                .send(PaneEvent::Output(id, buf[..n].to_vec()))
                                .is_err()
                            {
                                return;
                            }
                        }
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                let _ = events.send(PaneEvent::Exited(id));
            })
            .context("failed to start PTY reader thread")?;

        Ok(Self {
            master: pair.master,
            writer,
            child,
            parser: vt100::Parser::new(to_nz(rows), to_nz(cols), SCROLLBACK_LINES),
            rows,
            cols,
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
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    /// Resize both the PTY (child gets SIGWINCH) and the emulator screen.
    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<()> {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if (rows, cols) == (self.rows, self.cols) {
            return Ok(());
        }
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("failed to resize PTY")?;
        self.parser.set_size(to_nz(rows), to_nz(cols));
        self.rows = rows;
        self.cols = cols;
        Ok(())
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // The child may already have exited; a failed kill is harmless.
        let _ = self.child.kill();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    #[test]
    fn child_output_reaches_the_screen() {
        let (tx, rx) = channel();
        let mut cmd = CommandBuilder::new("sh");
        cmd.args(["-c", "printf rtmux-ok"]);
        let mut pane = Pane::spawn_command(7, 5, 40, cmd, tx).unwrap();

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut exited = false;
        while Instant::now() < deadline && !exited {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(PaneEvent::Output(id, bytes)) => {
                    assert_eq!(id, 7);
                    pane.feed(&bytes);
                }
                Ok(PaneEvent::Exited(id)) => {
                    assert_eq!(id, 7);
                    exited = true;
                }
                Err(_) => {}
            }
        }

        assert!(exited, "reader never reported exit");
        assert!(pane.screen().contents().contains("rtmux-ok"));
    }
}
