//! Drawing of the ufw view.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::{Load, ask_box, palette};

use super::{Failure, Modal, UfwView, delete_question};

impl UfwView {
    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        let [head, body, foot] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .areas(area);
        let heading = Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD);
        frame.render_widget(Paragraph::new(t!("ufw.title")).style(heading), head);
        self.draw_rules(frame, body);
        let note = Paragraph::new(self.note.clone().unwrap_or_default()).wrap(Wrap { trim: true });
        frame.render_widget(note.style(Style::new().fg(palette::muted())), foot);
        match &self.modal {
            Some(Modal::Add(form)) => form.draw(frame, area),
            Some(Modal::Delete(rule)) => draw_question(frame, area, delete_question(rule)),
            Some(Modal::Reload) => draw_question(frame, area, t!("ufw.ask_reload").into_owned()),
            None => {}
        }
    }

    /// The rules, the one under the cursor highlighted and kept in view.
    fn draw_rules(&self, frame: &mut Frame, area: Rect) {
        let lines: Vec<Line> = match &self.rules {
            Load::Ready(rules) if rules.is_empty() => vec![Line::from(t!("ufw.empty"))],
            Load::Ready(rules) => rules
                .iter()
                .enumerate()
                .map(|(at, rule)| {
                    let line = Line::from(rule.clone());
                    if at == self.cursor {
                        line.style(Style::new().add_modifier(Modifier::REVERSED))
                    } else {
                        line
                    }
                })
                .collect(),
            Load::Failed(failure) => vec![Line::from(failure_text(failure))],
            _ => vec![Line::from(t!("ufw.loading"))],
        };
        let height = usize::from(area.height);
        let offset = self.cursor.saturating_sub(height.saturating_sub(1));
        // Only the rules are rows; the message of an empty or failed list is not.
        let rules = match &self.rules {
            Load::Ready(rules) => rules.len(),
            _ => 0,
        };
        sysdeck_panel::click::list(area, offset, rules, self.cursor);
        let visible: Vec<_> = lines.into_iter().skip(offset).take(height).collect();
        frame.render_widget(Paragraph::new(visible), area);
    }
}

pub(super) fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::Denied => t!("ufw.denied"),
        Failure::Unavailable => t!("ufw.unavailable"),
        Failure::Other(reason) => t!("ufw.failed", reason = reason),
    }
    .into_owned()
}

fn draw_question(frame: &mut Frame, area: Rect, question: String) {
    ask_box(frame, area, 60, &[question]);
}
