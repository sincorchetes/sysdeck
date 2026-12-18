//! What can be drawn: the operations, with nothing in them that is not bounded.

/// Red, green and blue.
pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// The closest point inside a picture of this size.
    pub fn inside(self, width: u32, height: u32) -> Self {
        let last = |side: u32| i32::try_from(side.saturating_sub(1)).unwrap_or(i32::MAX);
        Self {
            x: self.x.clamp(0, last(width)),
            y: self.y.clamp(0, last(height)),
        }
    }
}

/// How a line or an outline looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub color: Rgb,
    /// In pixels.
    pub width: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// The top left of the text.
    pub at: Point,
    pub text: String,
    pub color: Rgb,
    /// The size of the letters, in pixels.
    pub size: u32,
}

/// One thing drawn. Two corners say a rectangle, whichever way they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Line {
        from: Point,
        to: Point,
        style: Style,
    },
    /// The head is at `to`.
    Arrow {
        from: Point,
        to: Point,
        style: Style,
    },
    Rect {
        from: Point,
        to: Point,
        style: Style,
        filled: bool,
    },
    Ellipse {
        from: Point,
        to: Point,
        style: Style,
        filled: bool,
    },
    Free {
        points: Vec<Point>,
        style: Style,
    },
    Text(Text),
    /// What is under the area becomes blocks.
    Pixelate {
        from: Point,
        to: Point,
    },
    /// What is under the area is blurred.
    Blur {
        from: Point,
        to: Point,
    },
}
