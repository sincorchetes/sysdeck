//! A swipe of three fingers on a touchpad changes the workspace, as in Hyprland and GNOME: the
//! compositor keeps it for itself. The swipes of any other number of fingers go to the program
//! under the pointer (`gestures.rs`).

/// How many fingers make the swipe that is the compositor's.
const FINGERS: u32 = 3;
/// How far a swipe has to go, in the units of libinput, to count: less is a hand that rested.
const FAR: f64 = 100.0;
/// How much more it has to go along than across: a diagonal swipe is not a choice.
const STRAIGHT: f64 = 2.0;

/// Whether a swipe of this many fingers is the compositor's.
pub fn is_ours(fingers: u32) -> bool {
    fingers == FINGERS
}

/// Which workspace a swipe goes to.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Previous,
    Next,
}

/// A swipe that is going on: how far it went each way.
#[derive(Debug, Default)]
pub struct Swipe {
    along: f64,
    across: f64,
}

impl Swipe {
    /// What one more movement adds. A number that is not one (libinput does not say it) is not
    /// added.
    pub fn add(&mut self, by: (f64, f64)) {
        if by.0.is_finite() && by.1.is_finite() {
            self.along += by.0;
            self.across += by.1;
        }
    }

    /// Where the swipe goes when it ends, if it goes anywhere: fingers that go to the left
    /// bring the next workspace, as the contents follow the fingers.
    pub fn step(&self, cancelled: bool) -> Option<Step> {
        let far = self.along.abs() >= FAR;
        let straight = self.along.abs() > STRAIGHT * self.across.abs();
        if cancelled || !far || !straight {
            return None;
        }
        Some(if self.along < 0.0 {
            Step::Next
        } else {
            Step::Previous
        })
    }
}

#[cfg(test)]
mod tests;
