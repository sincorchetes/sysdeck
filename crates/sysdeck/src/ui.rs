use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph},
};
use rust_i18n::t;

mod firewall;
mod rules;

use crate::{
    app::{App, Focus},
    panel::Panel,
};

/// Color palette (Catppuccin Mocha).
pub mod palette {
    use ratatui::style::Color;
    pub const BASE: Color = Color::Rgb(30, 30, 46);
    pub const SURFACE: Color = Color::Rgb(49, 50, 68);
    pub const TEXT: Color = Color::Rgb(205, 214, 244);
    pub const ACCENT: Color = Color::Rgb(137, 180, 250);
    pub const MUTED: Color = Color::Rgb(108, 112, 134);
}

/// Draws the whole screen. It takes the app mutably only to clamp the scroll offset
/// to the content it has just measured.
pub fn draw(frame: &mut Frame, app: &mut App) {
    frame.render_widget(
        Block::default().style(Style::new().bg(palette::BASE).fg(palette::TEXT)),
        frame.area(),
    );

    let [side, work] =
        Layout::horizontal([Constraint::Length(20), Constraint::Min(0)]).areas(frame.area());
    let work_focused = app.focus() == Focus::Work;

    let items: Vec<ListItem> = Panel::ALL
        .iter()
        .map(|p| ListItem::new(format!(" {}  {}", p.icon(), p.title())))
        .collect();
    let idx = Panel::ALL.iter().position(|p| *p == app.selected());
    let mut state = ListState::default().with_selected(idx);

    let list = List::new(items)
        .block(panel_block("sysdeck".to_owned(), !work_focused))
        .highlight_style(
            Style::new()
                .bg(palette::SURFACE)
                .fg(palette::ACCENT)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_stateful_widget(list, side, &mut state);

    let mut text = vec![
        // Two spaces: wide Nerd Font glyphs overlap a single one.
        Line::from(format!(
            "{}  {}",
            app.selected().icon(),
            app.selected().title()
        )),
        Line::from(""),
    ];
    text.extend(work_area_lines(app));

    let viewport = usize::from(work.height.saturating_sub(2)); // minus the borders
    app.clamp_scroll(text.len().saturating_sub(viewport));
    let scroll = u16::try_from(app.scroll()).unwrap_or(u16::MAX);
    let body = Paragraph::new(text)
        .block(panel_block(
            app.selected().title().into_owned(),
            work_focused,
        ))
        .scroll((scroll, 0));
    frame.render_widget(body, work);

    let help = if work_focused {
        t!("ui.help_work")
    } else {
        t!("ui.help_sidebar")
    };
    let help = Paragraph::new(help).style(Style::new().fg(palette::MUTED));
    let [_, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(work);
    frame.render_widget(help, footer);
}

fn work_area_lines(app: &App) -> Vec<Line<'static>> {
    match app.selected() {
        Panel::Firewall => {
            let mut out: Vec<Line<'static>> = firewall::lines(&app.firewall)
                .into_iter()
                .map(Line::from)
                .collect();
            let rules = rules::lines(&app.rules);
            if !rules.is_empty() {
                out.push(Line::from(""));
                out.extend(rules);
            }
            out
        }
        _ => vec![Line::styled(
            t!("ui.not_implemented").into_owned(),
            Style::new().fg(palette::MUTED),
        )],
    }
}

/// A rounded block; the one that has the focus gets the accent color.
fn panel_block(title: String, focused: bool) -> Block<'static> {
    let border: Color = if focused {
        palette::ACCENT
    } else {
        palette::MUTED
    };
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .title(title)
}

#[cfg(test)]
mod tests;
