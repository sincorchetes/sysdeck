//! The display over the keys: what was calculated before and what is typed on the left, what it
//! gives on the right, and the keys under them as `layout` placed them.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use super::text::{answer, bases, muted, status, typed};
use crate::keypad::{BASIC, Button, Kind, Press};
use crate::layout::{Area, Layout, Placed};
use crate::state::{Calculator, View};
use crate::ui::{Ui, Zone};

#[cfg(test)]
mod tests;

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    calculator: &Calculator,
    ui: &Ui,
    places: &Layout,
) {
    let display = within(area, places.display);
    frame.render_widget(Paragraph::new(display_lines(calculator)), display);
    for placed in &places.keys {
        draw_key(frame, area, calculator, ui, placed);
    }
    if calculator.view() == View::Scientific {
        hint_under(frame, area, places);
    }
}

/// A place counted from the corner of `area`, as a rectangle of the screen that does not leave it.
fn within(area: Rect, place: Area) -> Rect {
    let corner = (
        area.x.saturating_add(place.x),
        area.y.saturating_add(place.y),
    );
    Rect::new(corner.0, corner.1, place.width, place.height).intersection(area)
}

/// The four lines of the display: the last calculation, the line, what it gives, and in the scientific
/// view the status and the bases.
fn display_lines(calculator: &Calculator) -> Vec<Line<'static>> {
    let before = calculator
        .history()
        .back(0)
        .map(|entry| format!("{} = {}", entry.expression, entry.shown))
        .unwrap_or_default();
    let mut lines = vec![
        muted(before).right_aligned(),
        typed(calculator),
        answer(calculator).right_aligned(),
    ];
    if calculator.view() == View::Scientific {
        lines.push(status_and_bases(calculator));
    }
    lines
}

/// The view, the angle and the memory, and after them the bases of a whole number.
fn status_and_bases(calculator: &Calculator) -> Line<'static> {
    let mut spans = status(calculator).spans;
    if calculator.bases().is_some() {
        spans.push(Span::raw("  ·  "));
        spans.extend(bases(calculator).spans);
    }
    Line::from(spans)
}

/// The functions that can be typed, on the line under the keys if there is one.
fn hint_under(frame: &mut Frame, area: Rect, places: &Layout) {
    let bottom = places
        .keys
        .iter()
        .map(|placed| placed.area.y.saturating_add(placed.area.height))
        .max()
        .unwrap_or_default();
    let line = Rect::new(area.x, area.y.saturating_add(bottom), area.width, 1).intersection(area);
    frame.render_widget(Paragraph::new(muted(t!("functions").into_owned())), line);
}

fn draw_key(frame: &mut Frame, area: Rect, calculator: &Calculator, ui: &Ui, placed: &Placed) {
    let Some(button) = BASIC.get(placed.key) else {
        return;
    };
    // One cell is left free on the right, so that the keys do not run into each other.
    let place = Area {
        width: placed.area.width.saturating_sub(1),
        ..placed.area
    };
    let label = match button.press {
        Press::Decimal => calculator.decimal_char().to_string(),
        _ => button.label.to_owned(),
    };
    let style = style_of(button, ui, placed.key);
    let text = Paragraph::new(Line::from(label).centered()).style(style);
    frame.render_widget(text, within(area, place));
}

/// The colors of a key: lit if it was just pressed, inverted if it is the selected one while the keys
/// have the arrows, and otherwise by what it is.
fn style_of(button: &Button, ui: &Ui, key: usize) -> Style {
    if ui.pressed() == Some(key) {
        return on(palette::good());
    }
    if ui.zone() == Zone::Keypad && ui.selected() == key {
        return on(palette::accent());
    }
    let rest = Style::new().bg(palette::surface());
    match button.kind {
        Kind::Digit => rest.fg(palette::text()),
        Kind::Operator => rest.fg(palette::accent()),
        Kind::Erase => rest.fg(palette::warn()),
        Kind::Equals => on(palette::accent()),
        Kind::Function => rest.fg(palette::accent()),
        Kind::Mode => rest.fg(palette::muted()),
    }
}

/// The base color over `color`.
fn on(color: Color) -> Style {
    Style::new()
        .fg(palette::base())
        .bg(color)
        .add_modifier(Modifier::BOLD)
}
