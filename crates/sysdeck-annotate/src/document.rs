//! The list of operations over a picture, with undo and redo. Nothing gets in that is not
//! bounded: how many operations, how long a text, how many points, and where.

use crate::model::{Op, Point, Style, Text};

/// The largest side of a picture, and the most pixels: those of `sysdeck-shot`.
pub const LARGEST_SIDE: u32 = 16_384;
pub const MOST_PIXELS: u64 = 7680 * 4320 * 2;
/// The most operations kept, those undone included.
pub const MOST_OPERATIONS: usize = 256;
/// The most characters of a text.
pub const MOST_CHARACTERS: usize = 200;
/// The most points of a free hand line: the rest of the stroke is not followed.
pub const MOST_POINTS: usize = 4096;
pub const WIDTHS: (u32, u32) = (1, 32);
pub const SIZES: (u32, u32) = (8, 128);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The list is full.
    Full,
    /// It would change nothing: a shape with no size, a text with no letters.
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    width: u32,
    height: u32,
    done: Vec<Op>,
    undone: Vec<Op>,
}

/// Whether there can be a picture of this size.
pub fn fits(width: u32, height: u32) -> bool {
    (1..=LARGEST_SIDE).contains(&width)
        && (1..=LARGEST_SIDE).contains(&height)
        && u64::from(width) * u64::from(height) <= MOST_PIXELS
}

impl Document {
    /// `None` if there cannot be a picture of that size.
    pub fn new(width: u32, height: u32) -> Option<Self> {
        fits(width, height).then(|| Self {
            width,
            height,
            done: Vec::new(),
            undone: Vec::new(),
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// What is drawn, first to last.
    pub fn operations(&self) -> &[Op] {
        &self.done
    }

    /// Adds one operation, clamped to the picture. What is undone is lost.
    pub fn add(&mut self, op: Op) -> Result<(), Refused> {
        // What is undone is dropped by the add, so only what is drawn counts.
        if self.done.len() >= MOST_OPERATIONS {
            return Err(Refused::Full);
        }
        let op = self.fit(op)?;
        self.undone.clear();
        self.done.push(op);
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        self.done.pop().map(|op| self.undone.push(op)).is_some()
    }

    pub fn redo(&mut self) -> bool {
        self.undone.pop().map(|op| self.done.push(op)).is_some()
    }

    fn corner(&self, point: Point) -> Point {
        point.inside(self.width, self.height)
    }

    fn fit(&self, op: Op) -> Result<Op, Refused> {
        let fitted = match op {
            Op::Line { from, to, style } => {
                let (from, to) = self.two(from, to)?;
                Op::Line {
                    from,
                    to,
                    style: fit_style(style),
                }
            }
            Op::Arrow { from, to, style } => {
                let (from, to) = self.two(from, to)?;
                Op::Arrow {
                    from,
                    to,
                    style: fit_style(style),
                }
            }
            Op::Rect {
                from,
                to,
                style,
                filled,
            } => {
                let (from, to) = self.two(from, to)?;
                let style = fit_style(style);
                Op::Rect {
                    from,
                    to,
                    style,
                    filled,
                }
            }
            Op::Ellipse {
                from,
                to,
                style,
                filled,
            } => {
                let (from, to) = self.two(from, to)?;
                let style = fit_style(style);
                Op::Ellipse {
                    from,
                    to,
                    style,
                    filled,
                }
            }
            Op::Pixelate { from, to } => {
                let (from, to) = self.two(from, to)?;
                Op::Pixelate { from, to }
            }
            Op::Blur { from, to } => {
                let (from, to) = self.two(from, to)?;
                Op::Blur { from, to }
            }
            Op::Free { points, style } => {
                let points: Vec<Point> = points
                    .into_iter()
                    .take(MOST_POINTS)
                    .map(|point| self.corner(point))
                    .collect();
                if points.is_empty() {
                    return Err(Refused::Nothing);
                }
                Op::Free {
                    points,
                    style: fit_style(style),
                }
            }
            Op::Text(text) => Op::Text(self.fit_text(text)?),
        };
        Ok(fitted)
    }

    /// Two corners inside the picture that are not the same one.
    fn two(&self, from: Point, to: Point) -> Result<(Point, Point), Refused> {
        let (from, to) = (self.corner(from), self.corner(to));
        if from == to {
            return Err(Refused::Nothing);
        }
        Ok((from, to))
    }

    fn fit_text(&self, text: Text) -> Result<Text, Refused> {
        let characters: String = text
            .text
            .chars()
            .filter(|letter| !letter.is_control())
            .take(MOST_CHARACTERS)
            .collect();
        if characters.trim().is_empty() {
            return Err(Refused::Nothing);
        }
        Ok(Text {
            at: self.corner(text.at),
            text: characters,
            size: text.size.clamp(SIZES.0, SIZES.1),
            ..text
        })
    }
}

fn fit_style(style: Style) -> Style {
    Style {
        width: style.width.clamp(WIDTHS.0, WIDTHS.1),
        ..style
    }
}

#[cfg(test)]
mod tests;
