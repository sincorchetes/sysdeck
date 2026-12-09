//! Draws the calendar in the corner above the clock, over everything else, and says what in it
//! can be clicked: the arrows to the months and years, and the keys of its last line.

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::{Backdrop, box_line, click, palette};

use crate::calendar::{Calendar, WEEK_ROWS, Week};

pub const WIDTH: u16 = 28;
/// The border, the arrows, the weekdays, the weeks, a gap and the keys.
pub const HEIGHT: u16 = WEEK_ROWS as u16 + 6;
/// Columns taken by the week number and its gap, before the days.
const NUMBER: usize = 4;
/// The columns of the arrows and the columns on each side of the title, inside the box.
const ARROWS: usize = 5;
/// The line of the keys, counted from the top inside the box.
const KEYS_ROW: usize = WEEK_ROWS + 3;

/// Draws it when it is open, and says where: in the bottom right corner, above the last row.
pub fn draw(frame: &mut Frame, calendar: &Calendar) -> Option<Rect> {
    let month = calendar.month()?;
    let screen = frame.area();
    let width = WIDTH.min(screen.width);
    let height = HEIGHT.min(screen.height.saturating_sub(1));
    let rect = Rect {
        x: screen.right() - width,
        y: screen.bottom().saturating_sub(height + 1),
        width,
        height,
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(palette::accent()))
        .title(format!(" {} ", t!("calendar.title")))
        .style(Style::new().bg(palette::surface()).fg(palette::text()));
    let title = format!(
        "{} {}",
        t!(format!("calendar.months.m{}", month.month())),
        month.year()
    );
    let inside = click::inside(rect);
    let mut lines = vec![arrows(&title, usize::from(inside.width)), weekdays()];
    let today = calendar.today_in_month();
    lines.extend(calendar.weeks().iter().map(|week| row(week, today)));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    arrow_regions(inside);
    box_line(frame, rect, KEYS_ROW, &t!("calendar.hint"));
    Some(rect)
}

/// `« ‹   December 2026   › »`
fn arrows(title: &str, width: usize) -> Line<'static> {
    let middle = width.saturating_sub(2 * ARROWS);
    let accent = Style::new().fg(palette::accent());
    Line::from(vec![
        Span::styled(" \u{ab} \u{2039} ", accent),
        Span::styled(
            format!("{title:^middle$}"),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Span::styled(" \u{203a} \u{bb} ", accent),
    ])
}

/// What a click on each arrow stands for: the years go with up and down, the months with left
/// and right.
fn arrow_regions(inside: Rect) {
    let at = |from: u16, wide: u16, code| {
        click::add(
            Rect {
                x: inside.x + from,
                y: inside.y,
                width: wide,
                height: 1,
            },
            [code],
        );
    };
    let end = inside.width;
    at(0, 3, KeyCode::Up);
    at(3, 2, KeyCode::Left);
    at(end.saturating_sub(5), 3, KeyCode::Right);
    at(end.saturating_sub(2), 2, KeyCode::Down);
}

fn weekdays() -> Line<'static> {
    let names = t!("calendar.weekdays");
    Line::styled(
        format!(" {:>2} {}", t!("calendar.week"), names),
        Style::new().fg(palette::muted()),
    )
}

fn row(week: &Week, today: Option<i8>) -> Line<'static> {
    let number = week.number.map_or_else(String::new, |n| n.to_string());
    let mut spans = vec![Span::styled(
        format!(" {number:>width$} ", width = NUMBER - 2),
        Style::new().fg(palette::muted()),
    )];
    for day in week.days {
        let Some(day) = day else {
            spans.push(Span::raw("   "));
            continue;
        };
        let style = if Some(day) == today {
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::new().fg(palette::text())
        };
        spans.push(Span::styled(format!("{day:>2}"), style));
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests;
