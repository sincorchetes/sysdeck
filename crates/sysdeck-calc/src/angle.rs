use std::f64::consts::PI;

/// The unit of the angles that the trigonometric functions take and give.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Angle {
    #[default]
    Degrees,
    Radians,
    Gradians,
}

impl Angle {
    /// The next unit, for the key that switches it.
    pub fn next(self) -> Self {
        match self {
            Self::Degrees => Self::Radians,
            Self::Radians => Self::Gradians,
            Self::Gradians => Self::Degrees,
        }
    }

    pub(crate) fn to_radians(self, angle: f64) -> f64 {
        match self {
            Self::Degrees => angle.to_radians(),
            Self::Radians => angle,
            Self::Gradians => angle * PI / 200.0,
        }
    }

    pub(crate) fn angle_of(self, radians: f64) -> f64 {
        match self {
            Self::Degrees => radians.to_degrees(),
            Self::Radians => radians,
            Self::Gradians => radians * 200.0 / PI,
        }
    }
    /// Half a turn, when it is exact in `f64`; radians have no exact half turn.
    fn half_turn(self) -> Option<f64> {
        match self {
            Self::Degrees => Some(180.0),
            Self::Radians => None,
            Self::Gradians => Some(200.0),
        }
    }

    /// Whether the sine of `angle` is exactly zero (a whole number of half turns), so that
    /// `sin(180)` is `0` and not `1.2e-16`.
    pub(crate) fn sine_is_zero(self, angle: f64) -> bool {
        self.half_turn().is_some_and(|half| angle % half == 0.0)
    }

    /// Whether the cosine of `angle` is exactly zero: after whole half turns, a quarter either way.
    pub(crate) fn cosine_is_zero(self, angle: f64) -> bool {
        self.half_turn()
            .is_some_and(|half| (angle % half).abs() == half / 2.0)
    }
}
