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

## Build and run

```bash
cargo run --release
```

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

- `layout.rs` pure pane-tree geometry (splits, removal, rectangles)
- `workspace.rs` pure model of windows and panes
- `keys.rs` prefix state machine and key-to-bytes encoding
- `pane.rs` PTY child process (`portable-pty`) and screen emulation (`vt100`)
- `app.rs` ties the model to live panes and commands
- `ui.rs` rendering with `ratatui`
- `main.rs` event loop

## Limitations

- No detach/attach: closing the app ends all sessions.
- No scrollback navigation keys yet (2000 lines are kept in memory).
- No mouse support, no copy mode, no config file.

## Develop

```bash
cargo test
cargo clippy --all-targets
```
