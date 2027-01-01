//! Desktop frontend for rust-tmux. Owns the shared session state (windows, panes,
//! PTYs) and exposes it to the web UI through commands and events.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use base64::Engine;
use rust_tmux_core::layout::{PaneId, PaneTree, SplitAxis};
use rust_tmux_core::{Pty, Workspace};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

const DEFAULT_ROWS: u16 = 24;
const DEFAULT_COLS: u16 = 80;

#[derive(Default)]
struct Session {
    workspace: Workspace,
    ptys: HashMap<PaneId, Pty>,
}

struct GuiState(Mutex<Session>);

fn lock(state: &GuiState) -> MutexGuard<'_, Session> {
    // A poisoned lock only means another thread panicked; the data is still usable.
    state.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum TreeDto {
    Pane {
        id: PaneId,
    },
    Split {
        axis: &'static str,
        first: Box<TreeDto>,
        second: Box<TreeDto>,
    },
}

#[derive(Clone, Serialize)]
struct WindowDto {
    name: String,
    active: PaneId,
    tree: TreeDto,
}

#[derive(Clone, Serialize)]
struct StateDto {
    windows: Vec<WindowDto>,
    current: usize,
}

#[derive(Clone, Serialize)]
struct OutputEvent {
    id: PaneId,
    /// Raw PTY bytes, base64-encoded so they survive JSON.
    data: String,
}

fn axis_name(axis: SplitAxis) -> &'static str {
    match axis {
        SplitAxis::LeftRight => "leftRight",
        SplitAxis::TopBottom => "topBottom",
    }
}

fn tree_dto(tree: &PaneTree) -> TreeDto {
    match tree {
        PaneTree::Pane(id) => TreeDto::Pane { id: *id },
        PaneTree::Split {
            axis,
            first,
            second,
        } => TreeDto::Split {
            axis: axis_name(*axis),
            first: Box::new(tree_dto(first)),
            second: Box::new(tree_dto(second)),
        },
    }
}

fn snapshot(session: &Session) -> StateDto {
    StateDto {
        windows: session
            .workspace
            .windows
            .iter()
            .map(|w| WindowDto {
                name: w.name.clone(),
                active: w.active,
                tree: tree_dto(&w.tree),
            })
            .collect(),
        current: session.workspace.current,
    }
}

fn shell_name() -> String {
    std::env::var("SHELL")
        .or_else(|_| std::env::var("COMSPEC"))
        .ok()
        .and_then(|p| Path::new(&p).file_stem().map(|s| s.to_string_lossy().into_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "shell".into())
}

/// Start a shell for `id`. Output goes to the UI as `pane-output`; when the shell
/// exits the pane is removed and the UI receives a fresh `state`.
fn spawn_pane(app: &AppHandle, session: &mut Session, id: PaneId) -> anyhow::Result<()> {
    let output_app = app.clone();
    let exit_app = app.clone();
    let pty = Pty::spawn_shell(
        DEFAULT_ROWS,
        DEFAULT_COLS,
        move |bytes| {
            let event = OutputEvent {
                id,
                data: base64::engine::general_purpose::STANDARD.encode(bytes),
            };
            let _ = output_app.emit("pane-output", event);
        },
        move || on_pane_exit(&exit_app, id),
    )?;
    session.ptys.insert(id, pty);
    Ok(())
}

fn on_pane_exit(app: &AppHandle, id: PaneId) {
    let state = app.state::<GuiState>();
    let mut session = lock(&state);
    session.ptys.remove(&id);
    session.workspace.close_pane(id);
    let dto = snapshot(&session);
    let empty = session.workspace.is_empty();
    drop(session);
    let _ = app.emit("state", dto);
    if empty {
        app.exit(0);
    }
}

type CmdResult = Result<StateDto, String>;

fn fail(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

#[tauri::command]
fn init(app: AppHandle, state: State<GuiState>) -> CmdResult {
    let mut session = lock(&state);
    if session.workspace.is_empty() {
        let id = session.workspace.add_window(shell_name());
        if let Err(e) = spawn_pane(&app, &mut session, id) {
            session.workspace.close_pane(id);
            return Err(fail(e));
        }
    }
    Ok(snapshot(&session))
}

#[tauri::command]
fn split(app: AppHandle, state: State<GuiState>, axis: String) -> CmdResult {
    let axis = match axis.as_str() {
        "leftRight" => SplitAxis::LeftRight,
        "topBottom" => SplitAxis::TopBottom,
        other => return Err(format!("unknown split axis: {other}")),
    };
    let mut session = lock(&state);
    if let Some(new) = session.workspace.split_active(axis)
        && let Err(e) = spawn_pane(&app, &mut session, new)
    {
        session.workspace.close_pane(new);
        return Err(fail(e));
    }
    Ok(snapshot(&session))
}

#[tauri::command]
fn new_window(app: AppHandle, state: State<GuiState>) -> CmdResult {
    let mut session = lock(&state);
    let id = session.workspace.add_window(shell_name());
    if let Err(e) = spawn_pane(&app, &mut session, id) {
        session.workspace.close_pane(id);
        return Err(fail(e));
    }
    Ok(snapshot(&session))
}

#[tauri::command]
fn select_window(state: State<GuiState>, index: usize) -> CmdResult {
    let mut session = lock(&state);
    session.workspace.select_window(index);
    Ok(snapshot(&session))
}

#[tauri::command]
fn next_window(state: State<GuiState>) -> CmdResult {
    let mut session = lock(&state);
    session.workspace.next_window();
    Ok(snapshot(&session))
}

#[tauri::command]
fn prev_window(state: State<GuiState>) -> CmdResult {
    let mut session = lock(&state);
    session.workspace.prev_window();
    Ok(snapshot(&session))
}

#[tauri::command]
fn focus_next(state: State<GuiState>) -> CmdResult {
    let mut session = lock(&state);
    session.workspace.focus_next_pane();
    Ok(snapshot(&session))
}

#[tauri::command]
fn focus_pane(state: State<GuiState>, id: PaneId) -> CmdResult {
    let mut session = lock(&state);
    session.workspace.focus_pane(id);
    Ok(snapshot(&session))
}

#[tauri::command]
fn kill_active_pane(app: AppHandle, state: State<GuiState>) -> CmdResult {
    let mut session = lock(&state);
    if let Some(id) = session.workspace.active_pane() {
        // Dropping the Pty kills the shell; its reader then reports exit, which is ignored.
        session.ptys.remove(&id);
        session.workspace.close_pane(id);
    }
    if session.workspace.is_empty() {
        app.exit(0);
    }
    Ok(snapshot(&session))
}

#[tauri::command]
fn write_pane(state: State<GuiState>, id: PaneId, data: String) -> Result<(), String> {
    let mut session = lock(&state);
    let pty = session
        .ptys
        .get_mut(&id)
        .ok_or_else(|| format!("no such pane: {id}"))?;
    pty.write(data.as_bytes()).map_err(fail)
}

#[tauri::command]
fn resize_pane(state: State<GuiState>, id: PaneId, rows: u16, cols: u16) -> Result<(), String> {
    let mut session = lock(&state);
    let pty = session
        .ptys
        .get_mut(&id)
        .ok_or_else(|| format!("no such pane: {id}"))?;
    pty.resize(rows, cols).map_err(fail)
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

fn main() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(GuiState(Mutex::new(Session::default())))
        .invoke_handler(tauri::generate_handler![
            init,
            split,
            new_window,
            select_window,
            next_window,
            prev_window,
            focus_next,
            focus_pane,
            kill_active_pane,
            write_pane,
            resize_pane,
            quit_app
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("rust-tmux: failed to start: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_dto_serializes_splits_with_axis_names() {
        let mut tree = PaneTree::single(0);
        tree.split(0, SplitAxis::TopBottom, 1);
        let json = serde_json::to_value(tree_dto(&tree)).unwrap();
        assert_eq!(json["kind"], "split");
        assert_eq!(json["axis"], "topBottom");
        assert_eq!(json["first"]["id"], 0);
        assert_eq!(json["second"]["id"], 1);
    }

    #[test]
    fn snapshot_reports_current_window_and_names() {
        let mut session = Session::default();
        session.workspace.add_window("zsh");
        session.workspace.add_window("bash");
        let dto = serde_json::to_value(snapshot(&session)).unwrap();
        assert_eq!(dto["current"], 1);
        assert_eq!(dto["windows"][0]["name"], "zsh");
        assert_eq!(dto["windows"][1]["name"], "bash");
    }
}
