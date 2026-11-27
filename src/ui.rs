use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph},
};

use crate::{app::App, panel::Panel};

/// Paleta (Catppuccin Mocha).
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
        .block(panel_block("sysdeck"))
        .highlight_style(
            Style::new()
                .bg(palette::SURFACE)
                .fg(palette::ACCENT)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_stateful_widget(list, side, &mut state);

    let body = Paragraph::new(vec![
        Line::from(format!(
            "{} {}",
            app.selected().icon(),
            app.selected().title()
        )),
        Line::from(""),
        Line::styled(
            "Sin implementar todavía.",
            Style::new().fg(Color::Rgb(108, 112, 134)),
        ),
    ])
    .block(panel_block(app.selected().title()));
    frame.render_widget(body, work);

    let help =
        Paragraph::new(" ↑/k ↓/j: navegar · q: salir").style(Style::new().fg(palette::MUTED));
    let [_, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(work);
    frame.render_widget(help, footer);
}

fn panel_block(title: &str) -> Block<'_> {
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
            assert!(out.contains(p.title()), "falta {}", p.title());
        }
    }

    #[test]
    fn work_area_shows_selected_panel() {
        let mut app = App::new();
        app.next();
        assert!(render(&app).contains("Sin implementar"));
    }
}
