//! The shapes, drawn with rectangles and thick lines.

use crate::model::{Point, Style};
use crate::surface::Surface;

/// The wings of an arrow: how far from the line, in radians, and how long.
const WING_ANGLE: f64 = 0.5;
const WING_BASE: u32 = 10;
const WING_PER_WIDTH: u32 = 4;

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
    // A wing goes back from the head, so against the way the arrow points.
    let tip = |angle: f64| {
        Point::new(
            to.x.saturating_add((-wing * angle.cos()).round() as i32),
            to.y.saturating_add((-wing * angle.sin()).round() as i32),
        )
    };
    surface.line(to, tip(heading + WING_ANGLE), style.width, style.color);
    surface.line(to, tip(heading - WING_ANGLE), style.width, style.color);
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
    let (center, outer) = ((center_x, center_y), (reach_x, reach_y));
    // The outline is what the ellipse has that a smaller one, a line's width in, has not.
    let thick = f64::from(style.width);
    let inner = (!filled)
        .then_some((reach_x - thick, reach_y - thick))
        .filter(|(across, down)| *across > 0.0 && *down > 0.0);
    let last_row = i32::try_from(surface.height().saturating_sub(1)).unwrap_or(i32::MAX);
    for y in top.max(0)..=bottom.min(last_row) {
        let Some((first, last)) = row_span(center, outer, y) else {
            continue;
        };
        match inner.and_then(|reach| row_span(center, reach, y)) {
            Some((hole_first, hole_last)) => {
                surface.fill((first, y), (hole_first - 1, y), style.color);
                surface.fill((hole_last + 1, y), (last, y), style.color);
            }
            None => surface.fill((first, y), (last, y), style.color),
        }
    }
}

/// The columns an ellipse takes on row `y`, `None` if the row is above or under it.
fn row_span(center: (f64, f64), reach: (f64, f64), y: i32) -> Option<(i32, i32)> {
    let up = if reach.1 == 0.0 {
        0.0
    } else {
        (f64::from(y) - center.1) / reach.1
    };
    if up.abs() > 1.0 {
        return None;
    }
    let half = reach.0 * (1.0 - up * up).sqrt();
    Some((
        (center.0 - half).round() as i32,
        (center.0 + half).round() as i32,
    ))
}

/// The points one after the other; a single point is a dot.
pub fn free(surface: &mut Surface, points: &[Point], style: Style) {
    if let [only] = points {
        surface.dot(*only, style.width, style.color);
        return;
    }
    for pair in points.windows(2) {
        surface.line(pair[0], pair[1], style.width, style.color);
    }
}

#[cfg(test)]
mod tests;
