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
use crate::Angle;
use crate::keypad::{Arrangement, Button, Kind, Press, key_of};
use crate::keys::Action;
use crate::layout::{Area, Layout, Placed, VIEW_LINE};
use crate::state::{Calculator, View};
use crate::ui::{Ui, Zone};

#[cfg(test)]
mod science_tests;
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
    draw_view_line(frame, display, calculator);
    for placed in &places.keys {
        draw_key(frame, area, calculator, ui, placed);
    }
    // With the keys of the scientific block there is no need to list its functions: only when the
    // block does not fit and the keypad is the basic one is the list there, as text, under the keys.
    if calculator.view() == View::Scientific && places.arrangement == Arrangement::Basic {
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

/// The first three lines of the display: the last calculation, the line, and what it gives. The
/// fourth, the one of the view, is [`draw_view_line`].
fn display_lines(calculator: &Calculator) -> Vec<Line<'static>> {
    let before = calculator
        .history()
        .back(0)
        .map(|entry| format!("{} = {}", entry.expression, entry.shown))
        .unwrap_or_default();
    vec![
        muted(before).right_aligned(),
        typed(calculator),
        answer(calculator).right_aligned(),
    ]
}

/// The last line of the display, which a click turns into the other view: on the left, in the
/// scientific view, the status and the bases; on the right, how to go to the other view. The status
/// is cut where the hint begins, so that it never runs into it.
fn draw_view_line(frame: &mut Frame, display: Rect, calculator: &Calculator) {
    let line = Rect::new(
        display.x,
        display.y.saturating_add(VIEW_LINE),
        display.width,
        1,
    )
    .intersection(display);
    let scientific = calculator.view() == View::Scientific;
    let hint = t!(if scientific {
        "view_hint_basic"
    } else {
        "view_hint_scientific"
    })
    .into_owned();
    let hint_width = u16::try_from(hint.chars().count())
        .unwrap_or(u16::MAX)
        .min(line.width);
    let hint_at = Rect::new(
        line.x.saturating_add(line.width.saturating_sub(hint_width)),
        line.y,
        hint_width,
        line.height,
    );
    frame.render_widget(Paragraph::new(muted(hint)), hint_at);
    if scientific {
        let status = Rect {
            width: line.width.saturating_sub(hint_width.saturating_add(1)),
            ..line
        };
        frame.render_widget(Paragraph::new(status_and_bases(calculator)), status);
    }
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
    let Some(button) = key_of(placed.key) else {
        return;
    };
    // One cell is left free on the right, so that the keys do not run into each other.
    let place = Area {
        width: placed.area.width.saturating_sub(1),
        ..placed.area
    };
    let style = style_of(button, ui, placed.key);
    let text = Paragraph::new(Line::from(label_of(button, calculator)).centered()).style(style);
    frame.render_widget(text, within(area, place));
}

/// What a key says: the decimal mark of the language, the unit of the angles that `DEG` is changing
/// from, or its own label.
fn label_of(button: &Button, calculator: &Calculator) -> String {
    match button.press {
        Press::Decimal => calculator.decimal_char().to_string(),
        Press::Do(Action::CycleAngle) => angle_symbol(calculator.angle()).to_owned(),
        _ => button.label.to_owned(),
    }
}

/// The unit of the angles as it is written on a key, like the names of the functions: not translated.
fn angle_symbol(angle: Angle) -> &'static str {
    match angle {
        Angle::Degrees => "DEG",
        Angle::Radians => "RAD",
        Angle::Gradians => "GRD",
    }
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
