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

/// When a swipe does what it is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trigger {
    /// When the fingers are lifted, so that a swipe that is given up on is never done.
    #[default]
    Release,
    /// As soon as it has gone far enough and straight, with the fingers still down: it answers
    /// at once, and a swipe that is cancelled after that is done all the same.
    Threshold,
}

/// A swipe that is going on: how many fingers, when it acts, and how far it went each way.
#[derive(Debug)]
pub struct Swipe {
    fingers: u32,
    trigger: Trigger,
    /// It was done already, at the threshold.
    fired: bool,
    x: f64,
    y: f64,
}

impl Swipe {
    pub fn new(fingers: u32, trigger: Trigger) -> Self {
        Self {
            fingers,
            trigger,
            fired: false,
            x: 0.0,
            y: 0.0,
        }
    }

    pub fn fingers(&self) -> u32 {
        self.fingers
    }

    /// The way to go now, once, if the swipe acts at the threshold and has passed it: the fingers
    /// are still down. Never for one that acts when the fingers are lifted.
    pub fn fire(&mut self) -> Option<Direction> {
        if self.trigger != Trigger::Threshold || self.fired {
            return None;
        }
        let way = self.reached()?;
        self.fired = true;
        Some(way)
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

    /// Where the swipe goes when the fingers are lifted, if it goes anywhere: a cancelled one
    /// never does, and one that acts at the threshold did it already.
    pub fn direction(&self, cancelled: bool) -> Option<Direction> {
        if cancelled || self.trigger == Trigger::Threshold {
            None
        } else {
            self.reached()
        }
    }
}

/// What each swipe does, by the number of fingers and the way they go, and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Swipes {
    entries: Vec<((u32, Direction), Action)>,
    trigger: Trigger,
}

impl Default for Swipes {
    fn default() -> Self {
        Self {
            entries: vec![
                ((3, Direction::Left), Action::Step(Step::Next)),
                ((3, Direction::Right), Action::Step(Step::Previous)),
            ],
            trigger: Trigger::default(),
        }
    }
}

impl Swipes {
    /// Gives a swipe something to do, in place of what it did.
    pub fn bind(&mut self, fingers: u32, direction: Direction, action: Action) {
        self.unbind(fingers, direction);
        self.entries.push(((fingers, direction), action));
    }

    /// Leaves a swipe with nothing to do.
    pub fn unbind(&mut self, fingers: u32, direction: Direction) {
        self.entries.retain(|(key, _)| *key != (fingers, direction));
    }

    /// Leaves every swipe to the programs.
    pub fn off(&mut self) {
        self.entries.clear();
    }

    pub fn set_trigger(&mut self, trigger: Trigger) {
        self.trigger = trigger;
    }

    pub fn trigger(&self) -> Trigger {
        self.trigger
    }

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
