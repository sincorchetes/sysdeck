//! The size of the text: `Ctrl` with `+`, `-`, `0` or the wheel.

use winit::{
    event::MouseScrollDelta,
    keyboard::{Key, ModifiersState},
};

pub const DEFAULT_POINTS: f32 = 15.0;
const SMALLEST: f32 = 7.0;
const LARGEST: f32 = 48.0;
/// Pixels a touchpad scrolls for one step, so a swipe does not jump to the limit.
const PIXELS_PER_STEP: f64 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    In,
    Out,
    Reset,
}

impl Zoom {
    /// `=` zooms in too: it is where `+` is without `Shift` on some keyboards.
    pub fn of_key(key: &Key, modifiers: ModifiersState) -> Option<Self> {
        if !modifiers.control_key() || modifiers.alt_key() {
            return None;
        }
        let Key::Character(character) = key else {
            return None;
        };
        match character.as_str() {
            "+" | "=" => Some(Self::In),
            "-" => Some(Self::Out),
            "0" => Some(Self::Reset),
            _ => None,
        }
    }

    pub fn applied(self, points: f32) -> f32 {
        match self {
            Self::In => (points + 1.0).min(LARGEST),
            Self::Out => (points - 1.0).max(SMALLEST),
            Self::Reset => DEFAULT_POINTS,
        }
    }
}

/// What the wheel or a touchpad has turned and not yet used.
#[derive(Debug, Default)]
pub struct Wheel {
    pixels: f64,
}

impl Wheel {
    pub fn turn(&mut self, delta: MouseScrollDelta) -> Option<Zoom> {
        self.pixels += match delta {
            MouseScrollDelta::LineDelta(_, y) => f64::from(y) * PIXELS_PER_STEP,
            MouseScrollDelta::PixelDelta(position) => position.y,
        };
        if self.pixels.abs() < PIXELS_PER_STEP {
            return None;
        }
        let zoom = if self.pixels > 0.0 {
            Zoom::In
        } else {
            Zoom::Out
        };
        self.pixels = 0.0;
        Some(zoom)
    }
}

#[cfg(test)]
mod tests {
    use winit::dpi::PhysicalPosition;

    use super::*;

    fn key(character: &str, modifiers: ModifiersState) -> Option<Zoom> {
        Zoom::of_key(&Key::Character(character.into()), modifiers)
    }

    #[test]
    fn control_with_plus_minus_or_zero_zooms() {
        let control = ModifiersState::CONTROL;
        assert_eq!(key("+", control | ModifiersState::SHIFT), Some(Zoom::In));
        assert_eq!(key("=", control), Some(Zoom::In));
        assert_eq!(key("-", control), Some(Zoom::Out));
        assert_eq!(key("0", control), Some(Zoom::Reset));
    }

    #[test]
    fn other_keys_belong_to_the_program() {
        let with_alt = ModifiersState::CONTROL | ModifiersState::ALT;
        assert_eq!(key("+", ModifiersState::empty()), None);
        assert_eq!(key("-", with_alt), None);
        assert_eq!(key("_", ModifiersState::CONTROL), None);
        assert_eq!(key("c", ModifiersState::CONTROL), None);
    }

    #[test]
    fn the_size_stays_within_its_limits() {
        assert_eq!(Zoom::In.applied(15.0), 16.0);
        assert_eq!(Zoom::Out.applied(15.0), 14.0);
        assert_eq!(Zoom::In.applied(LARGEST), LARGEST);
        assert_eq!(Zoom::Out.applied(SMALLEST), SMALLEST);
        assert_eq!(Zoom::Reset.applied(30.0), DEFAULT_POINTS);
    }

    #[test]
    fn a_notch_of_the_wheel_is_one_step() {
        let mut wheel = Wheel::default();
        let notch = |y| MouseScrollDelta::LineDelta(0.0, y);
        assert_eq!(wheel.turn(notch(1.0)), Some(Zoom::In));
        assert_eq!(wheel.turn(notch(-1.0)), Some(Zoom::Out));
    }

    #[test]
    fn a_touchpad_adds_up_to_a_step() {
        let mut wheel = Wheel::default();
        let swipe = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 25.0));
        assert_eq!(wheel.turn(swipe), None);
        assert_eq!(wheel.turn(swipe), Some(Zoom::In));
    }
}
