//! The page flips that one card has finished, shared by the scanouts of its screens. They all read
//! the events of the same open card, and one read takes every event that is waiting: a scanout that
//! keeps only its own and drops the rest leaves the others waiting for an event that will not come
//! again, until their timeout resets the card (audit of 2026-12-30, S-02).

use std::cell::RefCell;
use std::rc::Rc;

/// No more screens than this are driven by one card; a flip past it is not kept.
const MOST: usize = 32;

/// The CRTCs (or any other name of a screen) whose flip came and was not yet taken by its scanout.
#[derive(Clone, Debug)]
pub struct Flips<T>(Rc<RefCell<Vec<T>>>);

impl<T> Default for Flips<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T: Copy + PartialEq> Flips<T> {
    /// Whether the flip of `own` had already come, read by another scanout; it is taken if so.
    pub fn take(&self, own: T) -> bool {
        let mut done = self.0.borrow_mut();
        let found = done.iter().position(|crtc| *crtc == own);
        found.map(|at| done.swap_remove(at)).is_some()
    }

    /// Goes through the flips of one read of the card: says whether `own` is among them, and keeps
    /// the others for their scanouts.
    pub fn sort_out(&self, flipped: impl IntoIterator<Item = T>, own: T) -> bool {
        let mut mine = false;
        for crtc in flipped {
            if crtc == own {
                mine = true;
            } else {
                self.note(crtc);
            }
        }
        mine
    }

    fn note(&self, crtc: T) {
        let mut done = self.0.borrow_mut();
        if !done.contains(&crtc) && done.len() < MOST {
            done.push(crtc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flip_of_another_screen_is_kept_for_it_and_taken_once() {
        let flips = Flips::default();
        assert!(!flips.sort_out([2, 3], 1));
        assert!(flips.take(2));
        assert!(!flips.take(2), "taken twice");
        assert!(flips.take(3));
        assert!(!flips.take(1));
    }

    #[test]
    fn its_own_flip_is_said_and_not_kept() {
        let flips = Flips::default();
        assert!(flips.sort_out([2, 1], 1));
        assert!(!flips.take(1));
        assert!(flips.take(2));
        assert!(!flips.sort_out(Vec::<u32>::new(), 1));
    }

    #[test]
    fn a_flip_is_kept_once_and_no_more_than_the_most_are_kept() {
        let flips = Flips::default();
        flips.sort_out([5, 5], 1);
        assert!(flips.take(5));
        assert!(!flips.take(5));
        flips.sort_out(0..100, 1000);
        assert_eq!(flips.0.borrow().len(), MOST);
        assert!(flips.take(31) && !flips.take(32));
    }

    #[test]
    fn the_scanouts_of_one_card_share_what_they_read() {
        let one = Flips::default();
        let other = one.clone();
        one.sort_out([7], 1);
        assert!(other.take(7));
    }
}
