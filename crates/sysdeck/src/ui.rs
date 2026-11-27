use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph, Tabs},
};
use rust_i18n::t;

mod firewall;
mod rules;

use crate::{
    app::{App, Focus},
    panel::Panel,
    rules_view::Tab,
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

    draw_work_area(frame, work, app);

    let help = if work_focused {
        t!("ui.help_work")
    } else {
        t!("ui.help_sidebar")
    };
    let help = Paragraph::new(help).style(Style::new().fg(palette::MUTED));
    let [_, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(work);
    frame.render_widget(help, footer);
}

/// The right-hand block: the panel's content, with a tab bar above it on the Firewall panel.
fn draw_work_area(frame: &mut Frame, area: ratatui::layout::Rect, app: &mut App) {
    let block = panel_block(
        app.selected().title().into_owned(),
        app.focus() == Focus::Work,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let is_firewall = app.selected() == Panel::Firewall;
    let (content_area, text) = if is_firewall {
        let [bar, rest] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
        frame.render_widget(tab_bar(app), bar);
        (rest, firewall_lines(app))
    } else {
        (inner, panel_lines(app))
    };

    app.clamp_scroll(text.len().saturating_sub(usize::from(content_area.height)));
    let scroll = u16::try_from(app.scroll()).unwrap_or(u16::MAX);
    frame.render_widget(Paragraph::new(text).scroll((scroll, 0)), content_area);
}

fn tab_bar(app: &App) -> Tabs<'static> {
    let tabs = app.tabs();
    let active = app.active_tab();
    let selected = tabs.iter().position(|t| *t == active).unwrap_or(0);
    Tabs::new(tabs.iter().map(rules::tab_label))
        .select(selected)
        .style(Style::new().fg(palette::MUTED))
        .highlight_style(
            Style::new()
                .fg(palette::ACCENT)
                .add_modifier(Modifier::BOLD),
        )
        .divider("│")
}

/// Content of a panel without tabs: its heading and what it has to show.
fn panel_lines(app: &App) -> Vec<Line<'static>> {
    vec![
        // Two spaces: wide Nerd Font glyphs overlap a single one.
        Line::from(format!(
            "{}  {}",
            app.selected().icon(),
            app.selected().title()
        )),
        Line::from(""),
        Line::styled(
            t!("ui.not_implemented").into_owned(),
            Style::new().fg(palette::MUTED),
        ),
    ]
}

/// Content of the active Firewall tab. Status shows the services, plus a notice while
/// the rules are not there; the other tabs list rules and only exist once they are.
fn firewall_lines(app: &App) -> Vec<Line<'static>> {
    match (app.active_tab(), &app.rules) {
        (Tab::Status, rules) => {
            let mut out: Vec<Line<'static>> = firewall::lines(&app.firewall)
                .into_iter()
                .map(Line::from)
                .collect();
            let notice = rules::notice(rules);
            if !notice.is_empty() {
                out.push(Line::from(""));
                out.extend(notice);
            }
            out
        }
        (tab, crate::app::Load::Ready(rules)) => rules::list(rules, &tab),
        // `active_tab` only returns a rules tab once the rules are loaded.
        _ => vec![],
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
