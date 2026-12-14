//! The words of the tree: what names a window and what can be asked of a container.

/// The name the compositor gives a window. The tree only compares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

/// The line along which the children of a container are ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// How a container shows its children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Side by side.
    #[default]
    SplitHorizontal,
    /// One above another.
    SplitVertical,
    /// One at a time, listed from top to bottom.
    Stacking,
    /// One at a time, listed from left to right.
    Tabbed,
}

impl Layout {
    pub(crate) fn axis(self) -> Axis {
        match self {
            Self::SplitHorizontal | Self::Tabbed => Axis::Horizontal,
            Self::SplitVertical | Self::Stacking => Axis::Vertical,
        }
    }

    pub(crate) fn split(axis: Axis) -> Self {
        match axis {
            Axis::Horizontal => Self::SplitHorizontal,
            Axis::Vertical => Self::SplitVertical,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub(crate) fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Up | Self::Down => Axis::Vertical,
        }
    }

    /// The side across from this one.
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }

    /// Whether it goes towards the first child.
    pub(crate) fn is_backwards(self) -> bool {
        matches!(self, Self::Left | Self::Up)
    }
}

/// Why something was not done. The tree is left as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// There are [`crate::MAX_WINDOWS`] already.
    TooManyWindows,
    /// The window is already in the tree.
    AlreadyOpen,
    /// It would nest more than [`crate::MAX_DEPTH`] containers.
    TooDeep,
}
