//! The pixels of a title bar, as the panels of sysdeck: a thin line along the top with the
//! name sitting on it, and the sides coming down from it to meet the frame of the window.

use sysdeck_look::{Colors, Rgb};
use sysdeck_wm_tree::Title;

/// The room before the text, on a screen with no scale.
pub const MARGIN: u32 = 12;
/// How thick the line is, and how far down it is, for the name to sit on it.
pub const LINE: u32 = 2;
pub const HEAD: u32 = 9;
/// The room of the line left open on each side of the name.
pub const GAP: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    Focused,
    /// Shown by its container, which does not have the keyboard.
    Chosen,
    Other,
}

impl Look {
    pub fn of(title: &Title) -> Self {
        match (title.focused, title.chosen) {
            (true, _) => Self::Focused,
            (false, true) => Self::Chosen,
            (false, false) => Self::Other,
        }
    }

    /// The color of the line and of the name: the accent where the keyboard is, the color of
    /// the text for the one a container shows, and a quiet one for the others.
    pub fn ink(self, colors: Colors) -> [u8; 3] {
        bytes(match self {
            Self::Focused => colors.accent,
            Self::Chosen => colors.text,
            Self::Other => colors.muted,
        })
    }
}

fn bytes(Rgb(red, green, blue): Rgb) -> [u8; 3] {
    [red, green, blue]
}

/// An opaque picture, four bytes a pixel: red, green, blue, alpha.
pub struct Canvas {
    width: u32,
    margin: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: u32, height: u32, margin: u32, [red, green, blue]: [u8; 3]) -> Self {
        let count = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            margin,
            pixels: [red, green, blue, 255].repeat(count),
        }
    }

    /// The width left for text between the margins.
    pub fn text_width(&self) -> u32 {
        self.width.saturating_sub(self.margin.saturating_mul(2))
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Paints a rectangle of one color; what falls outside the picture is left out.
    pub fn rectangle(&mut self, x: u32, y: u32, width: u32, height: u32, color: [u8; 3]) {
        let [red, green, blue] = color;
        let rows = self
            .pixels
            .chunks_exact_mut((self.width as usize).saturating_mul(4).max(4));
        for row in rows.skip(y as usize).take(height as usize) {
            let pixels = row.as_chunks_mut::<4>().0.iter_mut();
            for pixel in pixels.skip(x as usize).take(width as usize) {
                *pixel = [red, green, blue, 255];
            }
        }
    }

    /// Lays a rectangle of text color over what is there, as much as its alpha says. `x` is
    /// counted from the margin; what falls outside the margins is left out.
    pub fn blend(&mut self, x: i32, y: i32, width: u32, height: u32, color: [u8; 4]) {
        let [red, green, blue, alpha] = color;
        let left = i64::from(x).saturating_add(i64::from(self.margin));
        let first = i64::from(self.margin);
        let end = i64::from(self.width.saturating_sub(self.margin));
        for row in 0..i64::from(height) {
            let y = i64::from(y).saturating_add(row);
            for column in 0..i64::from(width) {
                let x = left.saturating_add(column);
                if x < first || x >= end {
                    continue;
                }
                if let Some(pixel) = self.pixel(x, y) {
                    for (under, over) in pixel.iter_mut().zip([red, green, blue]) {
                        *under = mix(*under, over, alpha);
                    }
                }
            }
        }
    }

    /// The color bytes of a pixel inside the picture.
    fn pixel(&mut self, x: i64, y: i64) -> Option<&mut [u8]> {
        let index = usize::try_from(y)
            .ok()?
            .checked_mul(self.width as usize)?
            .checked_add(usize::try_from(x).ok()?)?;
        let start = index.checked_mul(4)?;
        self.pixels.get_mut(start..start.checked_add(3)?)
    }
}

fn mix(under: u8, over: u8, alpha: u8) -> u8 {
    let kept = u32::from(under).saturating_mul(255_u32.saturating_sub(u32::from(alpha)));
    let laid = u32::from(over).saturating_mul(u32::from(alpha));
    u8::try_from(kept.saturating_add(laid) / 255).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_blended_inside_the_margins_only() {
        let mut canvas = Canvas::new(20, 2, 8, [0, 0, 0]);
        canvas.blend(-100, 0, 200, 1, [200, 100, 50, 255]);
        let lit: Vec<usize> = canvas
            .pixels()
            .chunks(4)
            .enumerate()
            .filter(|(_, pixel)| pixel.first() != Some(&0))
            .map(|(index, _)| index)
            .collect();
        assert_eq!(lit, (8..12).collect::<Vec<_>>());
    }

    #[test]
    fn a_title_can_be_read_in_every_profile() {
        for key in ["mocha", "latte", "gruvbox", "basic16"] {
            let colors = sysdeck_look::colors(Some(key));
            for look in [Look::Focused, Look::Chosen, Look::Other] {
                assert_ne!(look.ink(colors), bytes(colors.base), "{key}");
            }
            assert_eq!(Look::Focused.ink(colors), bytes(colors.accent));
            assert_ne!(Look::Focused.ink(colors), Look::Other.ink(colors), "{key}");
            assert_ne!(bytes(colors.muted), bytes(colors.base), "{key}");
        }
    }

    #[test]
    fn a_rectangle_is_painted_where_it_is_and_cut_at_the_edges() {
        let mut canvas = Canvas::new(4, 3, 0, [0, 0, 0]);
        canvas.rectangle(2, 1, 9, 9, [7, 8, 9]);
        let painted: Vec<usize> = canvas
            .pixels()
            .chunks(4)
            .enumerate()
            .filter(|(_, pixel)| pixel.first() == Some(&7))
            .map(|(index, _)| index)
            .collect();
        assert_eq!(painted, [6, 7, 10, 11]);
    }

    #[test]
    fn half_alpha_is_half_the_way() {
        assert_eq!(mix(0, 200, 128), 100);
        assert_eq!(mix(100, 200, 0), 100);
        assert_eq!(mix(100, 200, 255), 200);
    }
}
