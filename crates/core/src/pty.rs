//! A shell process attached to a pseudo-terminal. Output and exit are delivered
//! through callbacks from a reader thread, so each frontend decides how to
//! forward them (channel, Tauri event, ...). Terminal emulation is not done here.

use std::io::{ErrorKind, Read, Write};
use std::thread;

use anyhow::{Context, Result};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

pub struct Pty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    rows: u16,
    cols: u16,
}

impl Pty {
    /// Start the user's default shell.
    pub fn spawn_shell(
        rows: u16,
        cols: u16,
        on_output: impl FnMut(&[u8]) + Send + 'static,
        on_exit: impl FnOnce() + Send + 'static,
    ) -> Result<Self> {
        Self::spawn(CommandBuilder::new_default_prog(), rows, cols, on_output, on_exit)
    }

    /// Start an arbitrary command in a new PTY.
    pub fn spawn(
        mut cmd: CommandBuilder,
        rows: u16,
        cols: u16,
        mut on_output: impl FnMut(&[u8]) + Send + 'static,
        on_exit: impl FnOnce() + Send + 'static,
    ) -> Result<Self> {
        let rows = rows.max(1);
        let cols = cols.max(1);
        let pair = native_pty_system()
            .openpty(size(rows, cols))
            .context("failed to open a pseudo-terminal")?;

        cmd.env("TERM", "xterm-256color");
        let child = pair
            .slave
            .spawn_command(cmd)
            .context("failed to start the shell")?;
        // Close our copy of the slave so reads see EOF once the child exits.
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
            .name("pty-reader".into())
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => on_output(&buf[..n]),
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                on_exit();
            })
            .context("failed to start PTY reader thread")?;

        Ok(Self {
            master: pair.master,
            writer,
            child,
            rows,
            cols,
        })
    }

    /// Send keyboard input to the child.
    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    /// Resize the PTY so the child receives a window-size change.
    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<()> {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if (rows, cols) == (self.rows, self.cols) {
            return Ok(());
        }
        self.master
            .resize(size(rows, cols))
            .context("failed to resize PTY")?;
        self.rows = rows;
        self.cols = cols;
        Ok(())
    }

    pub fn size(&self) -> (u16, u16) {
        (self.rows, self.cols)
    }
}

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        // The child may already have exited; a failed kill is harmless.
        let _ = self.child.kill();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::time::{Duration, Instant};

    #[test]
    fn output_is_delivered_then_exit_is_reported() {
        let (out_tx, out_rx) = channel::<Vec<u8>>();
        let (exit_tx, exit_rx) = channel::<()>();
        let mut cmd = CommandBuilder::new("sh");
        cmd.args(["-c", "printf core-ok"]);
        let _pty = Pty::spawn(
            cmd,
            5,
            40,
            move |bytes| {
                let _ = out_tx.send(bytes.to_vec());
            },
            move || {
                let _ = exit_tx.send(());
            },
        )
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut collected = Vec::new();
        loop {
            assert!(Instant::now() < deadline, "timed out waiting for exit");
            while let Ok(chunk) = out_rx.try_recv() {
                collected.extend(chunk);
            }
            match exit_rx.recv_timeout(Duration::from_millis(100)) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => continue,
            }
        }
        while let Ok(chunk) = out_rx.try_recv() {
            collected.extend(chunk);
        }
        assert!(String::from_utf8_lossy(&collected).contains("core-ok"));
    }

    #[test]
    fn resize_updates_recorded_size() {
        let mut cmd = CommandBuilder::new("sh");
        cmd.args(["-c", "sleep 5"]);
        let mut pty = Pty::spawn(cmd, 10, 20, |_| {}, || {}).unwrap();
        assert_eq!(pty.size(), (10, 20));
        pty.resize(30, 90).unwrap();
        assert_eq!(pty.size(), (30, 90));
    }
}
