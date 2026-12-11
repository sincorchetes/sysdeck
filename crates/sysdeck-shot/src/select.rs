//! Choosing an area by dragging, and the picture of the choosing.

use crate::image::{Area, Image};

/// Dragging from one point to another.
#[derive(Debug, Default)]
pub struct Selection {
    from: Option<(u32, u32)>,
    to: (u32, u32),
}

impl Selection {
    pub fn press(&mut self, at: (u32, u32)) {
        self.from = Some(at);
        self.to = at;
    }

    /// True if what is chosen changed.
    pub fn drag(&mut self, at: (u32, u32)) -> bool {
        let moved = self.from.is_some() && self.to != at;
        if moved {
            self.to = at;
        }
        moved
    }

    /// The area from where it was pressed to where it is, both points inside.
    pub fn area(&self) -> Option<Area> {
        let (x, y) = self.from?;
        let (to_x, to_y) = self.to;
        Some(Area {
            x: x.min(to_x),
            y: y.min(to_y),
            width: x.abs_diff(to_x) + 1,
            height: y.abs_diff(to_y) + 1,
        })
    }

    /// The button is let go: what was chosen, unless it was only a click.
    pub fn release(&mut self) -> Option<Area> {
        let area = self.area().filter(|a| a.width > 3 && a.height > 3);
        self.from = None;
        area
    }
}

/// A point of the surface as a pixel of the picture, which it never leaves.
pub fn pixel(at: (f64, f64), image: &Image) -> (u32, u32) {
    let side = |value: f64, side: u32| {
        // A conversion from a float saturates, at zero too.
        (value as u32).min(side.saturating_sub(1))
    };
    (side(at.0, image.width), side(at.1, image.height))
}

/// The picture dimmed but for what is chosen, with a line around it, into `ARGB8888` as
/// `wl_shm` reads it, blue first. `canvas` has the size of the picture.
pub fn paint(canvas: &mut [u8], image: &Image, chosen: Option<Area>, edge: [u8; 3]) {
    let places = (0..image.height).flat_map(|y| (0..image.width).map(move |x| (x, y)));
    let pixels = canvas
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(image.pixels.as_chunks::<4>().0);
    for ((to, from), (x, y)) in pixels.zip(places) {
        let [red, green, blue, _] = *from;
        *to = match chosen.map(|area| place(area, x, y)) {
            Some(Place::Inside) => [blue, green, red, 0xff],
            Some(Place::Edge) => [edge[2], edge[1], edge[0], 0xff],
            _ => [blue / 2, green / 2, red / 2, 0xff],
        };
    }
}

enum Place {
    Inside,
    Edge,
    Outside,
}

/// The line is the first pixels out of the area, so it covers nothing of what is kept.
fn place(area: Area, x: u32, y: u32) -> Place {
    let right = area.x + area.width;
    let bottom = area.y + area.height;
    if x >= area.x && x < right && y >= area.y && y < bottom {
        Place::Inside
    } else if x + 2 >= area.x && x < right + 2 && y + 2 >= area.y && y < bottom + 2 {
        Place::Edge
    } else {
        Place::Outside
    }
}

#[cfg(test)]
mod tests;
