# rust-tmux

A tmux-style terminal multiplexer written in Rust. Split your terminal into panes,
keep several windows, and drive everything from a `Ctrl-b` prefix, like tmux.

Licensed under the [Apache License 2.0](LICENSE).

## Status

| Platform | Status |
|---|---|
| macOS | Built and smoke-tested (PTY launch, render, quit) |
| Linux | Uses the same Unix PTY path; not yet tested here |
| Windows | Uses ConPTY via `portable-pty`; not yet tested here |
| Android / iOS | Not in this version. Mobile OSes do not let an app spawn a local shell. Planned as a client that attaches to a remote rust-tmux host. |

## Two front ends, one core

- **Desktop app (Tauri, `src-tauri/` + `ui/`)**: each pane is an xterm.js terminal.
  The Rust backend owns the windows, panes and shells.
- **Terminal UI (`crates/tui/`)**: the same model drawn with `ratatui` in your terminal.

Both share the pane-tree and window logic in `crates/core/`.

## Build and run

Terminal UI:

```bash
cargo run -p rust-tmux --release
```

Desktop app (needs Node.js 20+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)):

```bash
npm install
npm run tauri dev       # development window
npm run tauri build     # installable bundle
```

The desktop app uses the same prefix keys as the terminal UI.

## Default keys (prefix `Ctrl-b`)

| Keys | Action |
|---|---|
| `Ctrl-b %` | Split the active pane left/right |
| `Ctrl-b "` | Split the active pane top/bottom |
| `Ctrl-b o` | Focus the next pane |
| `Ctrl-b x` | Kill the active pane |
| `Ctrl-b c` | New window |
| `Ctrl-b n` / `Ctrl-b p` | Next / previous window |
| `Ctrl-b 0`–`9` | Select window by number |
| `Ctrl-b d` | Quit (there is no background server yet, so detach = quit) |
| `Ctrl-b Ctrl-b` | Send a literal `Ctrl-b` to the pane |

Pane shells exit on their own (`exit`) and the pane is closed automatically.

## Architecture

Shared core (`crates/core/`, no UI dependencies):

- `layout.rs` pure pane-tree geometry (splits, removal, rectangles)
- `workspace.rs` pure model of windows and panes
- `pty.rs` shell process on a pseudo-terminal (`portable-pty`)

Terminal UI (`crates/tui/`):

- `keys.rs` prefix state machine and key-to-bytes encoding
- `pane.rs` PTY plus screen emulation (`vt100`)
- `app.rs` ties the model to live panes and commands
- `ui.rs` rendering with `ratatui`
- `main.rs` event loop

Desktop app (`src-tauri/` backend, `ui/` frontend):

- `src-tauri/src/main.rs` Tauri commands and the `state` / `pane-output` events
- `ui/src/main.js` split-pane rendering with xterm.js
- `ui/src/keymap.js` prefix state machine (tested with `node --test`)

## Limitations

- No detach/attach: closing the app ends all sessions.
- No scrollback navigation keys yet (2000 lines are kept in memory).
- No mouse support, no copy mode, no config file.

## Develop

```bash
cargo test
cargo clippy --all-targets
```
