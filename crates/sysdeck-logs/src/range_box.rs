//! The box where the two ends of a time range are chosen, part by part.

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::{Backdrop, palette};

use crate::range::{Moment, PARTS, Range};

const WIDTH: u16 = 60;
const HEIGHT: u16 = 9;
const DAY: u64 = 86_400_000_000;
/// What each part is written between, and how wide it is.
const LAYOUT: [(&str, usize); PARTS] = [("", 4), ("-", 2), ("-", 2), (" ", 2), (":", 2)];

/// What a key did to the box.
#[derive(Debug, PartialEq, Eq)]
pub enum RangeOutcome {
    Open,
    Cancelled,
    /// `Enter`: the range chosen; with both ends off, none.
    Chosen(Range),
}

struct End {
    on: bool,
    moment: Moment,
}

pub struct RangeBox {
    ends: [End; 2],
    end: usize,
    part: usize,
    /// The digits typed into the part under the cursor so far.
    typed: String,
    refused: bool,
}

impl RangeBox {
    /// Starts from the range in use, or from the last day.
    pub fn new(range: Range, now: u64) -> Self {
        let fresh = range.is_open();
        let from = End {
            on: fresh || range.since.is_some(),
            moment: Moment::at(range.since.unwrap_or(now.saturating_sub(DAY))),
        };
        let to = End {
            on: range.until.is_some(),
            moment: Moment::at(range.until.unwrap_or(now)),
        };
        Self {
            ends: [from, to],
            end: 0,
            part: 2,
            typed: String::new(),
            refused: false,
        }
    }

    fn range(&self) -> Range {
        let [from, to] = &self.ends;
        Range {
            since: from.on.then(|| from.moment.microseconds()),
            until: to.on.then(|| to.moment.last_microsecond()),
        }
    }

    /// Moves along the parts, from the end of one line to the start of the other.
    fn along(&mut self, delta: isize) {
        let all = (2 * PARTS).cast_signed();
        let at = (self.end * PARTS + self.part).cast_signed();
        let to = (at + delta).rem_euclid(all).cast_unsigned();
        (self.end, self.part) = (to / PARTS, to % PARTS);
        self.typed.clear();
    }

    /// A digit goes into the part; once the part is full the cursor moves on.
    fn digit(&mut self, digit: char) {
        let width = LAYOUT[self.part].1;
        self.typed.push(digit);
        let end = &mut self.ends[self.end];
        end.on = true;
        if self.typed.len() >= width {
            let value = self.typed.parse().unwrap_or(0);
            end.moment.set(self.part, value);
            self.along(1);
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> RangeOutcome {
        self.refused = false;
        match code {
            KeyCode::Esc => return RangeOutcome::Cancelled,
            KeyCode::Enter => {
                let range = self.range();
                if range.since.zip(range.until).is_none_or(|(a, b)| a <= b) {
                    return RangeOutcome::Chosen(range);
                }
                self.refused = true;
            }
            KeyCode::Left => self.along(-1),
            KeyCode::Right => self.along(1),
            KeyCode::Tab | KeyCode::BackTab => self.along(PARTS.cast_signed()),
            KeyCode::Up | KeyCode::Down => {
                let delta = if code == KeyCode::Up { 1 } else { -1 };
                let end = &mut self.ends[self.end];
                end.on = true;
                end.moment.step(self.part, delta);
                self.typed.clear();
            }
            KeyCode::Char(' ') => self.ends[self.end].on = !self.ends[self.end].on,
            KeyCode::Char(c) if c.is_ascii_digit() => self.digit(c),
            _ => {}
        }
        RangeOutcome::Open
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
            .title(format!(" {} ", t!("range_title")))
            .border_style(Style::new().fg(palette::accent()));
        let muted = |text: String| Line::styled(text, Style::new().fg(palette::muted()));
        let last = if self.refused {
            Line::styled(
                format!(" {}", t!("range_backwards")),
                Style::new().fg(palette::bad()),
            )
        } else {
            muted(format!(" {}", t!("range_hint")))
        };
        let lines = vec![
            Line::raw(""),
            self.line(0, &t!("range_from")),
            self.line(1, &t!("range_to")),
            Line::raw(""),
            last,
            muted(format!(" {}", t!("range_hint_off"))),
        ];
        frame.render_widget(Backdrop, rect);
        frame.render_widget(Paragraph::new(lines).block(block), rect);
    }

    fn line(&self, at: usize, label: &str) -> Line<'static> {
        let end = &self.ends[at];
        let base = Style::new().fg(if end.on {
            palette::text()
        } else {
            palette::muted()
        });
        let mark = if end.on { "[x]" } else { "[ ]" };
        let mut spans = vec![Span::styled(format!("  {mark} {label:<7}"), base)];
        for (part, (before, width)) in LAYOUT.iter().enumerate() {
            let selected = at == self.end && part == self.part;
            let value = if selected && !self.typed.is_empty() {
                format!("{:_<width$}", self.typed)
            } else {
                format!("{:0width$}", end.moment.part(part))
            };
            let style = if selected {
                base.bg(palette::surface()).add_modifier(Modifier::BOLD)
            } else {
                base
            };
            spans.push(Span::styled((*before).to_owned(), base));
            spans.push(Span::styled(value, style));
        }
        spans.push(Span::styled(" UTC", base));
        Line::from(spans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_780_000_000_000_000;

    fn press(range: &mut RangeBox, codes: &[KeyCode]) -> RangeOutcome {
        codes
            .iter()
            .map(|c| range.handle_key(*c))
            .last()
            .unwrap_or(RangeOutcome::Open)
    }

    #[test]
    fn it_starts_with_the_last_day_and_no_end() {
        let mut range = RangeBox::new(Range::default(), NOW);
        let RangeOutcome::Chosen(chosen) = range.handle_key(KeyCode::Enter) else {
            panic!("not chosen");
        };
        assert_eq!(chosen.since, Some(Moment::at(NOW - DAY).microseconds()));
        assert_eq!(chosen.until, None);
    }

    #[test]
    fn digits_fill_a_part_and_move_on() {
        let mut range = RangeBox::new(Range::default(), NOW);
        // The day, then the hour, then the minute of the start.
        press(
            &mut range,
            &"010830".chars().map(KeyCode::Char).collect::<Vec<_>>(),
        );
        let from = range.ends[0].moment;
        assert_eq!((from.day, from.hour, from.minute), (1, 8, 30));
        assert_eq!((range.end, range.part), (1, 0), "on to the other end");
    }

    #[test]
    fn a_range_that_goes_backwards_is_refused_and_both_ends_can_be_off() {
        let mut range = RangeBox::new(Range::default(), NOW);
        press(&mut range, &[KeyCode::Tab, KeyCode::Left, KeyCode::Left]);
        range.end = 1;
        range.part = 0;
        range.handle_key(KeyCode::Down);
        assert_eq!(range.handle_key(KeyCode::Enter), RangeOutcome::Open);
        assert!(range.refused);
        range.handle_key(KeyCode::Char(' '));
        range.handle_key(KeyCode::Tab);
        range.handle_key(KeyCode::Char(' '));
        assert_eq!(
            range.handle_key(KeyCode::Enter),
            RangeOutcome::Chosen(Range::default())
        );
    }

    #[test]
    fn escape_cancels() {
        let mut range = RangeBox::new(Range::default(), NOW);
        assert_eq!(range.handle_key(KeyCode::Esc), RangeOutcome::Cancelled);
    }
}
