//! Rendering: pane borders, emulated screen contents and the status bar.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::App;
use rust_tmux_core::layout::Rect as CoreRect;
use rust_tmux_core::layout::{PaneId, content_rect};

pub fn draw(frame: &mut Frame, app: &App) {
    let [main, status] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());

    if let Some(win) = app.workspace.current_window() {
        for (id, rect) in win.tree.rects(core_rect(main)) {
            draw_pane(frame, app, id, rect, id == win.active);
        }
    }
    draw_status(frame, app, status);
}

fn draw_pane(frame: &mut Frame, app: &App, id: PaneId, rect: CoreRect, focused: bool) {
    let border_color = if focused { Color::Green } else { Color::DarkGray };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(border_color))
        .title(format!(" pane {id} "));
    frame.render_widget(block, to_tui(rect));

    let inner = content_rect(rect);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let Some(pane) = app.panes.get(&id) else {
        return;
    };
    let screen = pane.screen();

    {
        let buf = frame.buffer_mut();
        for row in 0..inner.height {
            for col in 0..inner.width {
                let Some(cell) = screen.cell(row, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let Some(out) = buf.cell_mut((inner.x + col, inner.y + row)) else {
                    continue;
                };
                let contents = cell.contents();
                out.set_symbol(if contents.is_empty() { " " } else { contents });
                out.set_style(cell_style(cell));
            }
        }
    }

    if focused && !screen.hide_cursor() {
        let (row, col) = screen.cursor_position();
        if row < inner.height && col < inner.width {
            frame.set_cursor_position((inner.x + col, inner.y + row));
        }
    }
}

fn cell_style(cell: &vt100::Cell) -> Style {
    let mut fg = map_color(cell.fgcolor());
    let mut bg = map_color(cell.bgcolor());
    if cell.inverse() {
        std::mem::swap(&mut fg, &mut bg);
    }
    let mut modifiers = Modifier::empty();
    if cell.bold() {
        modifiers |= Modifier::BOLD;
    }
    if cell.italic() {
        modifiers |= Modifier::ITALIC;
    }
    if cell.underline() {
        modifiers |= Modifier::UNDERLINED;
    }
    Style::new().fg(fg).bg(bg).add_modifier(modifiers)
}

fn map_color(color: vt100::Color) -> Color {
    match color {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![Span::styled(
        " rust-tmux ",
        Style::new().bg(Color::Green).fg(Color::Black),
    )];
    for (i, win) in app.workspace.windows.iter().enumerate() {
        let style = if i == app.workspace.current {
            Style::new().bg(Color::Cyan).fg(Color::Black)
        } else {
            Style::new().fg(Color::Gray)
        };
        spans.push(Span::styled(format!(" {i}:{} ", win.name), style));
    }
    if app.prefix_pending() {
        spans.push(Span::styled(
            " PREFIX ",
            Style::new().bg(Color::Magenta).fg(Color::White),
        ));
    }
    if !app.status.is_empty() {
        spans.push(Span::styled(
            format!(" {}", app.status),
            Style::new().fg(Color::Yellow),
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::new().bg(Color::Black)),
        area,
    );
}

fn core_rect(r: Rect) -> CoreRect {
    CoreRect::new(r.x, r.y, r.width, r.height)
}

fn to_tui(r: CoreRect) -> Rect {
    Rect::new(r.x, r.y, r.width, r.height)
}
