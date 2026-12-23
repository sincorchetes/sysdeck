//! The swipes of a touchpad that are the compositor's: which number of fingers and which way
//! do what. Out of the box, three fingers to the left bring the next workspace and to the right
//! the previous one, as in Hyprland and GNOME; the swipes of any other number of fingers go to
//! the program under the pointer (`gestures.rs`).

use sysdeck_wm_tree::Direction;

use crate::keys::Action;

/// How far a swipe has to go, in the units of libinput, to count: less is a hand that rested.
const FAR: f64 = 100.0;
/// How much more it has to go along than across: a diagonal swipe is not a choice.
const STRAIGHT: f64 = 2.0;

/// Which workspace a swipe goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Previous,
    Next,
}

/// A swipe that is going on: how many fingers, and how far it went each way.
#[derive(Debug)]
pub struct Swipe {
    fingers: u32,
    x: f64,
    y: f64,
}

impl Swipe {
    pub fn new(fingers: u32) -> Self {
        Self {
            fingers,
            x: 0.0,
            y: 0.0,
        }
    }

    pub fn fingers(&self) -> u32 {
        self.fingers
    }

    /// What one more movement adds. A number that is not one (libinput does not say it) is not
    /// added.
    pub fn add(&mut self, by: (f64, f64)) {
        if by.0.is_finite() && by.1.is_finite() {
            self.x += by.0;
            self.y += by.1;
        }
    }

    /// The way the fingers have gone so far, if it is a choice: far enough, and along one side
    /// more than twice as much as across.
    pub fn reached(&self) -> Option<Direction> {
        let (along, across, along_x) = if self.x.abs() >= self.y.abs() {
            (self.x, self.y, true)
        } else {
            (self.y, self.x, false)
        };
        let far = along.abs() >= FAR;
        let straight = along.abs() > STRAIGHT * across.abs();
        if !far || !straight {
            return None;
        }
        Some(match (along_x, along.is_sign_negative()) {
            (true, true) => Direction::Left,
            (true, false) => Direction::Right,
            (false, true) => Direction::Up,
            (false, false) => Direction::Down,
        })
    }

    /// Where the swipe goes when it ends, if it goes anywhere: a cancelled one never does.
    pub fn direction(&self, cancelled: bool) -> Option<Direction> {
        if cancelled { None } else { self.reached() }
    }
}

/// What each swipe does, by the number of fingers and the way they go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Swipes {
    entries: Vec<((u32, Direction), Action)>,
}

impl Default for Swipes {
    fn default() -> Self {
        Self {
            entries: vec![
                ((3, Direction::Left), Action::Step(Step::Next)),
                ((3, Direction::Right), Action::Step(Step::Previous)),
            ],
        }
    }
}

impl Swipes {
    /// Whether a swipe of this many fingers is the compositor's: it is as soon as one way of it
    /// has something to do, because the way is known only when it ends.
    pub fn is_ours(&self, fingers: u32) -> bool {
        self.entries.iter().any(|((has, _), _)| *has == fingers)
    }

    /// What a swipe of these fingers that went this way does, if anything.
    pub fn action(&self, fingers: u32, direction: Direction) -> Option<Action> {
        self.entries
            .iter()
            .find(|(key, _)| *key == (fingers, direction))
            .map(|(_, action)| *action)
    }
}

#[cfg(test)]
mod tests;
