//! Drawing of the Session panel: the choices, and the question over them.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::{ask_box_with, palette};

use crate::{bus::Logind, model::Choice, panel::SessionPanel};

const QUESTION_WIDTH: u16 = 56;

pub fn draw<L: Logind>(panel: &SessionPanel<L>, frame: &mut Frame, area: Rect) {
    let [list, note] = Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(area);
    frame.render_widget(Paragraph::new(lines(panel)), list);
    let words = panel.note.clone().unwrap_or_default();
    let note_style = Style::new().fg(palette::bad());
    frame.render_widget(
        Paragraph::new(words)
            .style(note_style)
            .wrap(Wrap { trim: true }),
        note,
    );
    if let Some(question) = panel.asking.and_then(Choice::question) {
        ask_box_with(frame, area, QUESTION_WIDTH, &[question], &t!("answers"));
    }
}

fn lines<L: Logind>(panel: &SessionPanel<L>) -> Vec<Line<'static>> {
    panel
        .choices
        .iter()
        .enumerate()
        .map(|(at, choice)| {
            let number = Choice::ALL
                .iter()
                .position(|c| c == choice)
                .map_or(0, |n| n + 1);
            let line = Line::from(format!(" {}  {number}  {}", choice.icon(), choice.label()));
            if at == panel.cursor {
                line.style(Style::new().add_modifier(Modifier::REVERSED))
            } else {
                line
            }
        })
        .collect()
}
