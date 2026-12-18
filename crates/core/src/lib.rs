//! Shared model for rust-tmux frontends: pane layout, windows and PTY processes.
//! Frontends (terminal UI, desktop GUI) own rendering and input; this crate
//! owns the state that both must agree on.

pub mod layout;
pub mod pty;
pub mod workspace;

pub use layout::{PaneId, PaneTree, Rect, SplitAxis};
pub use pty::Pty;
pub use workspace::{Window, Workspace};
