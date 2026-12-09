//! Drawing of the zones view.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::{Load, ask_box, palette};

use super::{Failure, Modal, Open, ZonesView, model::Change, model::Zones};

impl ZonesView {
    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        let [head, body, foot] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .areas(area);
        let (title, lines, cursor) = match &self.open {
            Some(open) => (
                t!("zones.zone", zone = open.zone),
                entry_lines(open),
                open.cursor,
            ),
            None => (t!("zones.title"), zone_lines(&self.zones), self.cursor),
        };
        let heading = Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD);
        frame.render_widget(Paragraph::new(title).style(heading), head);
        draw_list(frame, body, lines, cursor);
        let note = self.note.clone().unwrap_or_default();
        let foot_text = Paragraph::new(note).wrap(Wrap { trim: true });
        frame.render_widget(foot_text.style(Style::new().fg(palette::muted())), foot);
        match &self.modal {
            Some(Modal::AddService(form) | Modal::AddPort(form)) => form.draw(frame, area),
            Some(Modal::Confirm(change)) => draw_question(frame, area, change),
            None => {}
        }
    }
}

/// The list with the line under the cursor highlighted and kept in view.
fn draw_list(frame: &mut Frame, area: Rect, mut lines: Vec<Line<'static>>, cursor: usize) {
    if let Some(line) = lines.get_mut(cursor) {
        *line = line
            .clone()
            .style(Style::new().add_modifier(Modifier::REVERSED));
    }
    let height = usize::from(area.height);
    let offset = cursor.saturating_sub(height.saturating_sub(1));
    sysdeck_panel::click::list(area, offset, lines.len(), cursor);
    let visible: Vec<_> = lines.into_iter().skip(offset).take(height).collect();
    frame.render_widget(Paragraph::new(visible), area);
}

fn zone_lines(zones: &Load<Zones, Failure>) -> Vec<Line<'static>> {
    match zones {
        Load::Ready(all) => all
            .zones
            .iter()
            .map(|zone| {
                let mut text = zone.name.clone();
                if zone.name == all.default {
                    text = format!("{text} ({})", t!("zones.default"));
                }
                let bound = [zone.interfaces.as_slice(), zone.sources.as_slice()].concat();
                if !bound.is_empty() {
                    text = format!("{text}  {}", bound.join(", "));
                }
                Line::from(text)
            })
            .collect(),
        Load::Failed(failure) => vec![Line::from(failure_text(failure))],
        _ => vec![Line::from(t!("zones.loading"))],
    }
}

fn entry_lines(open: &Open) -> Vec<Line<'static>> {
    match &open.entries {
        Load::Ready(entries) if entries.is_empty() => vec![Line::from(t!("zones.empty"))],
        Load::Ready(entries) => entries.iter().map(|e| Line::from(e.to_string())).collect(),
        Load::Failed(failure) => vec![Line::from(failure_text(failure))],
        _ => vec![Line::from(t!("zones.loading"))],
    }
}

pub(super) fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::Denied => t!("zones.denied"),
        Failure::Unavailable => t!("zones.unavailable"),
        Failure::NotSaved(reason) => t!("zones.not_saved", reason = reason),
        Failure::Other(reason) => t!("zones.failed", reason = reason),
    }
    .into_owned()
}

/// The question before a change, with the warning that fits it.
pub(super) fn question(change: &Change) -> Vec<String> {
    let (asked, warning) = match change {
        Change::Add { zone, entry } => (
            t!("zones.ask_add", entry = entry.to_string(), zone = zone),
            None,
        ),
        Change::Remove { zone, entry } => (
            t!("zones.ask_remove", entry = entry.to_string(), zone = zone),
            entry.is_ssh().then(|| t!("zones.warn_ssh")),
        ),
        Change::SetDefault { zone } => (
            t!("zones.ask_default", zone = zone),
            Some(t!("zones.warn_default")),
        ),
    };
    let mut lines = vec![asked.into_owned()];
    lines.extend(warning.map(|w| w.into_owned()));
    lines
}

fn draw_question(frame: &mut Frame, area: Rect, change: &Change) {
    ask_box(frame, area, 60, &question(change));
}
