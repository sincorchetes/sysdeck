use std::time::Duration;

use super::*;

#[derive(Default)]
struct Fake {
    shown: Vec<(usize, usize, Vec<Rect>)>,
    fails: bool,
}

impl Screen for Fake {
    fn size(&self) -> (u32, u32) {
        (4, 2)
    }

    fn refresh_hz(&self) -> u32 {
        60
    }

    fn present(&mut self, src: &[u8], stride: usize, damage: &[Rect]) -> io::Result<Duration> {
        if self.fails {
            return Err(io::Error::other("the card went"));
        }
        self.shown.push((src.len(), stride, damage.to_vec()));
        Ok(Duration::ZERO)
    }
}

fn rect() -> Rect {
    Rect {
        x: 1,
        y: 0,
        w: 2,
        h: 1,
    }
}

fn presenter(slot: &Slot<Fake>) -> (Shared<Fake>, Lost) {
    let lost = Lost::default();
    (
        Shared {
            slot: Rc::clone(slot),
            lost: Rc::clone(&lost),
        },
        lost,
    )
}

#[test]
fn what_is_shown_goes_to_the_scanout_of_the_slot_as_it_came() {
    let slot: Slot<Fake> = Slot::default();
    *slot.borrow_mut() = Some(Fake::default());
    let (mut presenter, lost) = presenter(&slot);
    presenter.present(&[0; 32], 16, &[rect()]).unwrap();
    let slot = slot.borrow();
    let shown = &slot.as_ref().unwrap().shown;
    assert_eq!(shown, &[(32, 16, vec![rect()])]);
    assert!(!lost.get());
}

#[test]
fn with_no_scanout_nothing_is_shown_and_it_is_not_an_error_nor_a_loss() {
    let slot: Slot<Fake> = Slot::default();
    let (mut presenter, lost) = presenter(&slot);
    presenter.present(&[0; 32], 16, &[rect()]).unwrap();
    assert!(!lost.get());
    // The scanout that comes back is given what is shown from then on.
    *slot.borrow_mut() = Some(Fake::default());
    presenter.present(&[0; 32], 16, &[]).unwrap();
    assert_eq!(slot.borrow().as_ref().unwrap().shown.len(), 1);
}

#[test]
fn a_scanout_that_fails_is_a_loss_that_the_loop_sees_and_not_an_error_that_ends_the_server() {
    let slot: Slot<Fake> = Slot::default();
    *slot.borrow_mut() = Some(Fake {
        fails: true,
        ..Fake::default()
    });
    let (mut presenter, lost) = presenter(&slot);
    assert!(presenter.present(&[0; 32], 16, &[]).is_ok());
    assert!(lost.get());
}

#[test]
fn a_slot_that_is_borrowed_is_an_error_and_not_a_panic() {
    let slot: Slot<Fake> = Slot::default();
    let (mut presenter, lost) = presenter(&slot);
    let _held = slot.borrow_mut();
    let error = presenter.present(&[0; 32], 16, &[]).unwrap_err();
    assert_eq!(error.to_string(), "the screen is in use");
    assert!(!lost.get());
}
