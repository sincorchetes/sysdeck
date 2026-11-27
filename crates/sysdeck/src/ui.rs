use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph},
};
use rust_i18n::t;

mod firewall;

use crate::{app::App, panel::Panel};

/// Color palette (Catppuccin Mocha).
pub mod palette {
    use ratatui::style::Color;
    pub const BASE: Color = Color::Rgb(30, 30, 46);
    pub const SURFACE: Color = Color::Rgb(49, 50, 68);
    pub const TEXT: Color = Color::Rgb(205, 214, 244);
    pub const ACCENT: Color = Color::Rgb(137, 180, 250);
    pub const MUTED: Color = Color::Rgb(108, 112, 134);
}

pub fn draw(frame: &mut Frame, app: &App) {
    frame.render_widget(
        Block::default().style(Style::new().bg(palette::BASE).fg(palette::TEXT)),
        frame.area(),
    );

    let [side, work] =
        Layout::horizontal([Constraint::Length(20), Constraint::Min(0)]).areas(frame.area());

    let items: Vec<ListItem> = Panel::ALL
        .iter()
        .map(|p| ListItem::new(format!(" {}  {}", p.icon(), p.title())))
        .collect();
    let idx = Panel::ALL.iter().position(|p| *p == app.selected());
    let mut state = ListState::default().with_selected(idx);

    let list = List::new(items)
        .block(panel_block("sysdeck".to_owned()))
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
    let body = Paragraph::new(text).block(panel_block(app.selected().title().into_owned()));
    frame.render_widget(body, work);

    let help = Paragraph::new(t!("ui.help")).style(Style::new().fg(palette::MUTED));
    let [_, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(work);
    frame.render_widget(help, footer);
}

fn work_area_lines(app: &App) -> Vec<Line<'static>> {
    match app.selected() {
        Panel::Firewall => firewall::lines(&app.firewall)
            .into_iter()
            .map(Line::from)
            .collect(),
        _ => vec![Line::styled(
            t!("ui.not_implemented").into_owned(),
            Style::new().fg(palette::MUTED),
        )],
    }
}

fn panel_block(title: String) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(palette::ACCENT))
        .title(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn render(app: &App) -> String {
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| draw(f, app)).unwrap();
        term.backend().to_string()
    }

    #[test]
    fn lists_all_panels() {
        let out = render(&App::new());
        for p in Panel::ALL {
            assert!(out.contains(&*p.title()), "missing {}", p.title());
        }
    }

    #[test]
    fn only_the_selected_row_is_highlighted() {
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| draw(f, &App::new())).unwrap();
        let buf = term.backend().buffer();
        // Items start below the top border; x=3 is inside the sidebar.
        assert_eq!(buf[(3, 1)].bg, palette::SURFACE);
        assert_eq!(buf[(3, 2)].bg, palette::BASE);
    }

    #[test]
    fn firewall_panel_shows_its_state() {
        let mut app = App::new();
        app.prev(); // Bluetooth -> Firewall
        assert!(render(&app).contains("Loading firewall status"));
    }

    #[test]
    fn work_area_header_leaves_room_for_wide_icons() {
        let mut app = App::new();
        app.next(); // WiFi
        let header = format!("{}  {}", Panel::Wifi.icon(), Panel::Wifi.title());
        assert!(render(&app).contains(&header));
    }

    #[test]
    fn blocks_have_rounded_borders() {
        assert!(render(&App::new()).contains('╭'));
    }

    #[test]
    fn work_area_shows_selected_panel() {
        let mut app = App::new();
        app.next();
        assert!(render(&app).contains("Not implemented"));
    }
}
