//! Draws the menu of choices (signals or nicenesses) over the work area.

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, Paragraph},
};
use sysdeck_panel::{Backdrop, click, palette};

use crate::menu::{Choice, Menu, Step};

const BORDER: u16 = 2;
/// Space left between the menu and the edges of a small work area.
const MARGIN: u16 = 2;

pub fn draw<T: Choice>(frame: &mut Frame, area: Rect, menu: &Menu<T>) {
    let place = show(frame, area, T::title(&menu.target), lines(menu));
    click_menu(frame, place, menu);
}

/// A click on a choice chooses it, which is moving to it and pressing `Enter`; the line of keys
/// below the choices can be clicked too.
fn click_menu<T: Choice>(frame: &mut Frame, place: Rect, menu: &Menu<T>) {
    let inside = click::inside(place);
    let choices = menu.items.len();
    if let Step::Confirming(_) = menu.step {
        // What is waiting for a yes: the question, then the keys that answer it.
        sysdeck_panel::box_line(frame, place, choices + 2, &T::help_confirm());
        return;
    }
    for at in 0..choices {
        let Ok(line) = u16::try_from(at) else { break };
        if line >= inside.height {
            break;
        }
        let mut keys = click::moves(menu.selected, at);
        keys.push(KeyCode::Enter);
        click::add(
            Rect {
                y: inside.y + line,
                height: 1,
                ..inside
            },
            keys,
        );
    }
    sysdeck_panel::box_line(frame, place, choices + 1, &T::help_choose());
}

/// A box with `title` and `lines` over the middle of `area`, as wide as its longest line.
/// Returns where it was drawn.
pub(crate) fn show(
    frame: &mut Frame,
    area: Rect,
    title: String,
    lines: Vec<Line<'static>>,
) -> Rect {
    let wanted = lines.iter().map(|line| line.width()).max().unwrap_or(0);
    let width = u16::try_from(wanted).unwrap_or(u16::MAX) + BORDER + 1;
    let width = width.min(area.width.saturating_sub(MARGIN));
    let height = (u16::try_from(lines.len()).unwrap_or(u16::MAX) + BORDER).min(area.height);
    let place = centered(area, width, height);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(palette::accent()))
        .title(title)
        .style(Style::new().bg(palette::surface()).fg(palette::text()));
    frame.render_widget(Backdrop, place);
    frame.render_widget(Paragraph::new(lines).block(block), place);
    place
}

fn lines<T: Choice>(menu: &Menu<T>) -> Vec<Line<'static>> {
    let muted = Style::new().fg(palette::muted());
    let mut lines: Vec<Line<'static>> = menu
        .items
        .iter()
        .enumerate()
        .map(|(at, choice)| {
            let style = if at == menu.selected {
                Style::new().add_modifier(Modifier::REVERSED)
            } else {
                Style::new()
            };
            Line::styled(choice.label(), style)
        })
        .collect();
    lines.push(Line::default());
    match menu.step {
        Step::Choosing => lines.push(Line::styled(T::help_choose(), muted)),
        Step::Confirming(choice) => {
            lines.push(Line::styled(
                choice.question(&menu.target),
                Style::new()
                    .fg(palette::warn())
                    .add_modifier(Modifier::BOLD),
            ));
            lines.push(Line::styled(T::help_confirm(), muted));
        }
    }
    lines
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests;
