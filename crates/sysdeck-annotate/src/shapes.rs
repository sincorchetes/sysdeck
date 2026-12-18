//! The shapes, drawn with rectangles and thick lines.

use crate::model::{Point, Style};
use crate::surface::Surface;

/// The wings of an arrow: how far from the line, in radians, and how long.
const WING_ANGLE: f64 = 0.5;
const WING_BASE: u32 = 10;
const WING_PER_WIDTH: u32 = 4;
/// The fewest and most segments an ellipse is drawn with.
const SEGMENTS: (f64, f64) = (16.0, 1440.0);

/// The corners ordered: left and top first.
fn ordered(from: Point, to: Point) -> ((i32, i32), (i32, i32)) {
    (
        (from.x.min(to.x), from.y.min(to.y)),
        (from.x.max(to.x), from.y.max(to.y)),
    )
}

pub fn arrow(surface: &mut Surface, from: Point, to: Point, style: Style) {
    surface.line(from, to, style.width, style.color);
    let across = f64::from(to.x) - f64::from(from.x);
    let down = f64::from(to.y) - f64::from(from.y);
    let length = across.hypot(down);
    if length == 0.0 {
        return;
    }
    let wing = f64::from(WING_BASE + WING_PER_WIDTH * style.width).min(length);
    let heading = down.atan2(across);
    for turn in [WING_ANGLE, -WING_ANGLE] {
        let back = heading + std::f64::consts::PI + turn;
        let tip = Point::new(
            to.x.saturating_add((wing * back.cos()).round() as i32),
            to.y.saturating_add((wing * back.sin()).round() as i32),
        );
        surface.line(to, tip, style.width, style.color);
    }
}

pub fn rectangle(surface: &mut Surface, from: Point, to: Point, style: Style, filled: bool) {
    let ((left, top), (right, bottom)) = ordered(from, to);
    let thick = i32::try_from(style.width).unwrap_or(i32::MAX);
    let color = style.color;
    let narrow = right.saturating_sub(left) < thick.saturating_mul(2)
        || bottom.saturating_sub(top) < thick.saturating_mul(2);
    if filled || narrow {
        surface.fill((left, top), (right, bottom), color);
        return;
    }
    surface.fill((left, top), (right, top + thick - 1), color);
    surface.fill((left, bottom - thick + 1), (right, bottom), color);
    surface.fill((left, top), (left + thick - 1, bottom), color);
    surface.fill((right - thick + 1, top), (right, bottom), color);
}

pub fn ellipse(surface: &mut Surface, from: Point, to: Point, style: Style, filled: bool) {
    let ((left, top), (right, bottom)) = ordered(from, to);
    let middle = |first: i32, last: i32| (f64::from(first) + f64::from(last)) / 2.0;
    let reach = |first: i32, last: i32| (f64::from(last) - f64::from(first)) / 2.0;
    let (center_x, center_y) = (middle(left, right), middle(top, bottom));
    let (reach_x, reach_y) = (reach(left, right), reach(top, bottom));
    if filled {
        let last_row = i32::try_from(surface.height().saturating_sub(1)).unwrap_or(i32::MAX);
        for y in top.max(0)..=bottom.min(last_row) {
            let up = if reach_y == 0.0 {
                0.0
            } else {
                (f64::from(y) - center_y) / reach_y
            };
            let half = reach_x * (1.0 - up * up).max(0.0).sqrt();
            let (first, last) = ((center_x - half).round(), (center_x + half).round());
            surface.fill((first as i32, y), (last as i32, y), style.color);
        }
        return;
    }
    let steps = (4.0 * (reach_x + reach_y)).clamp(SEGMENTS.0, SEGMENTS.1);
    let at = |step: f64| {
        let angle = step / steps * std::f64::consts::TAU;
        Point::new(
            (center_x + reach_x * angle.cos()).round() as i32,
            (center_y + reach_y * angle.sin()).round() as i32,
        )
    };
    let mut before = at(0.0);
    for step in 1..=steps as u32 {
        let next = at(f64::from(step));
        surface.line(before, next, style.width, style.color);
        before = next;
    }
}

/// The points one after the other; a single point is a dot.
pub fn free(surface: &mut Surface, points: &[Point], style: Style) {
    match points {
        [] => {}
        [only] => surface.dot(*only, style.width, style.color),
        _ => {
            for pair in points.windows(2) {
                surface.line(pair[0], pair[1], style.width, style.color);
            }
        }
    }
}

#[cfg(test)]
mod tests;
