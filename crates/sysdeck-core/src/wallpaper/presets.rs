//! The gradients that are ready, to start from.

use super::{Direction, Gradient, Role, Shape};

/// A gradient with a name of its own.
#[derive(Debug, PartialEq, Eq)]
pub struct Preset {
    /// What the Settings panel translates into the name that is shown.
    pub key: &'static str,
    pub shape: Shape,
    pub direction: Direction,
    pub colors: &'static [Role],
}

impl Preset {
    pub fn is(&self, gradient: &Gradient) -> bool {
        self.shape == gradient.shape
            && self.direction == gradient.direction
            && self.colors == gradient.colors.as_slice()
    }
}

pub const PRESETS: [Preset; 6] = [
    Preset {
        key: "dusk",
        shape: Shape::Linear,
        direction: Direction::Vertical,
        colors: &[Role::Base, Role::Surface, Role::Accent],
    },
    Preset {
        key: "ocean",
        shape: Shape::Linear,
        direction: Direction::Diagonal,
        colors: &[Role::Base, Role::Accent],
    },
    Preset {
        key: "ember",
        shape: Shape::Linear,
        direction: Direction::Vertical,
        colors: &[Role::Base, Role::Warn, Role::Bad],
    },
    Preset {
        key: "meadow",
        shape: Shape::Linear,
        direction: Direction::Diagonal,
        colors: &[Role::Base, Role::Good],
    },
    Preset {
        key: "spotlight",
        shape: Shape::Radial,
        direction: Direction::Vertical,
        colors: &[Role::Surface, Role::Base],
    },
    Preset {
        key: "mist",
        shape: Shape::Linear,
        direction: Direction::Horizontal,
        colors: &[Role::Surface, Role::Base, Role::Surface],
    },
];
