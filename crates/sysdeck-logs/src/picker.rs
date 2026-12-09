//! The list of units to pick the one whose entries are shown, with a line that narrows it.

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::Backdrop;
use sysdeck_panel::{PAGE, palette};

use crate::panel::unit_name;

const WIDTH: u16 = 64;
const HEIGHT: u16 = 19;
/// The lines above the list of units: what is typed, the kind and a gap.
const HEADER_LINES: u16 = 3;
/// The kinds of unit that can be shown alone, after "all of them".
const KINDS: [&str; 6] = ["service", "timer", "target", "socket", "mount", "scope"];

/// What a key did to the picker.
#[derive(Debug, PartialEq, Eq)]
pub enum Picked {
    Open,
    Cancelled,
    /// Enter on a unit, or on "any" (`None`).
    Chosen(Option<String>),
}

pub struct UnitPicker {
    /// The units the journal has, or `None` until the job has told.
    pub(crate) units: Option<Vec<String>>,
    pub(crate) typed: String,
    pub(crate) at: usize,
    /// Which of `KINDS` is shown, counting from one; zero shows every kind.
    kind: usize,
    /// The unit shown now, which the cursor starts on.
    current: Option<String>,
}

impl UnitPicker {
    pub fn new(current: Option<String>) -> Self {
        Self {
            units: None,
            typed: String::new(),
            at: 0,
            kind: 0,
            current,
        }
    }

    /// The journal's answer: the cursor goes to the unit that is shown now.
    pub fn fill(&mut self, units: Vec<String>) {
        self.units = Some(units);
        self.at = self
            .current
            .as_ref()
            .and_then(|c| self.rows().iter().position(|r| r.as_ref() == Some(c)))
            .unwrap_or(0);
    }

    /// What can be picked now: "any" (`None`) while nothing is typed, then the units that have
    /// what is typed in their name. A name typed that the journal does not list is offered as it
    /// is, as it may be one that has not written in the time looked at.
    pub fn rows(&self) -> Vec<Option<String>> {
        let needle = self.typed.to_lowercase();
        let suffix = self.kind().map(|k| format!(".{k}"));
        let mut rows: Vec<Option<String>> = vec![];
        if needle.is_empty() && suffix.is_none() {
            rows.push(None);
        }
        rows.extend(
            self.units
                .iter()
                .flatten()
                .filter(|u| u.to_lowercase().contains(&needle))
                .filter(|u| suffix.as_ref().is_none_or(|s| u.ends_with(s)))
                .cloned()
                .map(Some),
        );
        if rows.is_empty() && unit_name(&self.typed) {
            rows.push(Some(self.typed.clone()));
        }
        rows
    }

    fn kind(&self) -> Option<&'static str> {
        self.kind.checked_sub(1).map(|at| KINDS[at])
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Picked {
        let last = self.rows().len().saturating_sub(1);
        match code {
            KeyCode::Esc => return Picked::Cancelled,
            KeyCode::Enter => {
                return match self.rows().into_iter().nth(self.at) {
                    Some(row) => Picked::Chosen(row),
                    None => Picked::Open,
                };
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let all = KINDS.len() + 1;
                let delta = if code == KeyCode::Tab { 1 } else { all - 1 };
                self.kind = (self.kind + delta) % all;
                self.at = 0;
            }
            KeyCode::Down => self.at = (self.at + 1).min(last),
            KeyCode::Up => self.at = self.at.saturating_sub(1),
            KeyCode::PageDown => self.at = (self.at + PAGE).min(last),
            KeyCode::PageUp => self.at = self.at.saturating_sub(PAGE),
            KeyCode::Home => self.at = 0,
            KeyCode::End => self.at = last,
            KeyCode::Backspace => {
                self.typed.pop();
                self.at = 0;
            }
            KeyCode::Char(c) if self.typed.len() < 128 && unit_name(&c.to_string()) => {
                self.typed.push(c);
                self.at = 0;
            }
            _ => {}
        }
        Picked::Open
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        let width = WIDTH.min(area.width);
        let height = HEIGHT.min(area.height);
        let rect = Rect {
            x: area.x + (area.width - width) / 2,
            y: area.y + (area.height - height) / 2,
            width,
            height,
        };
        let block = Block::bordered()
            .title(format!(" {} ", t!("unit_title")))
            .border_style(Style::new().fg(palette::accent()));
        frame.render_widget(Backdrop, rect);
        frame.render_widget(Paragraph::new(self.lines(height)).block(block), rect);
        self.click_rows(rect);
    }

    /// A click on a unit moves the cursor to it; on the chosen one, it picks it.
    fn click_rows(&self, rect: Rect) {
        let room = usize::from(rect.height).saturating_sub(7).max(1);
        let first = (self.at + 1).saturating_sub(room);
        let inside = sysdeck_panel::click::inside(rect);
        // The search, the kind and a gap come before the units.
        let list = Rect {
            y: inside.y + HEADER_LINES,
            height: u16::try_from(room).unwrap_or(u16::MAX),
            ..inside
        };
        sysdeck_panel::click::list(list, first, self.rows().len(), self.at);
    }

    fn lines(&self, height: u16) -> Vec<Line<'static>> {
        let muted = |text: String| Line::styled(text, Style::new().fg(palette::muted()));
        let mut lines = vec![
            Line::styled(
                format!("  > {}_", self.typed),
                Style::new()
                    .fg(palette::accent())
                    .add_modifier(Modifier::BOLD),
            ),
            Line::styled(
                format!(
                    "  {}",
                    t!(
                        "unit_kind",
                        kind = self
                            .kind()
                            .map_or_else(|| t!("any").into_owned(), str::to_owned)
                    )
                ),
                Style::new().fg(palette::muted()),
            ),
            Line::raw(""),
        ];
        let room = usize::from(height).saturating_sub(7).max(1);
        if self.units.is_none() {
            lines.push(muted(format!("  {}", t!("loading"))));
        } else {
            let rows = self.rows();
            let first = (self.at + 1).saturating_sub(room);
            for (n, row) in rows.iter().enumerate().skip(first).take(room) {
                let name = row.clone().unwrap_or_else(|| t!("unit_any").into_owned());
                let style = if n == self.at {
                    Style::new().fg(palette::text()).bg(palette::surface())
                } else {
                    Style::new().fg(palette::text())
                };
                lines.push(Line::styled(format!("  {name}"), style));
            }
            if rows.is_empty() {
                lines.push(muted(format!("  {}", t!("unit_none"))));
            }
        }
        lines.push(Line::raw(""));
        lines.push(muted(format!(" {}", t!("unit_hint"))));
        lines
    }
}

#[cfg(test)]
mod tests;
