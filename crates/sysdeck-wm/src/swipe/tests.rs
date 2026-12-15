use super::*;

fn swiped(moves: &[(f64, f64)]) -> Swipe {
    let mut swipe = Swipe::default();
    moves.iter().for_each(|by| swipe.add(*by));
    swipe
}

#[test]
fn only_three_fingers_are_the_compositors() {
    assert!(is_ours(3));
    for fingers in [0, 1, 2, 4, 5] {
        assert!(!is_ours(fingers), "{fingers}");
    }
}

#[test]
fn fingers_that_go_left_bring_the_next_workspace_and_those_that_go_right_the_previous() {
    assert_eq!(
        swiped(&[(-60.0, 1.0), (-60.0, -2.0)]).step(false),
        Some(Step::Next)
    );
    assert_eq!(
        swiped(&[(70.0, 0.0), (40.0, 3.0)]).step(false),
        Some(Step::Previous)
    );
}

#[test]
fn a_swipe_that_did_not_go_far_enough_or_straight_or_was_cancelled_goes_nowhere() {
    assert_eq!(swiped(&[(-99.0, 0.0)]).step(false), None);
    assert_eq!(swiped(&[(-100.0, 0.0)]).step(false), Some(Step::Next));
    // Along must be more than twice across.
    assert_eq!(swiped(&[(-150.0, 75.0)]).step(false), None);
    assert_eq!(swiped(&[(-150.0, 74.0)]).step(false), Some(Step::Next));
    assert_eq!(swiped(&[(-150.0, -75.0)]).step(false), None);
    // Up and down is not a choice either.
    assert_eq!(swiped(&[(5.0, 300.0)]).step(false), None);
    assert_eq!(swiped(&[(-300.0, 0.0)]).step(true), None);
    assert_eq!(Swipe::default().step(false), None);
}

#[test]
fn what_is_not_a_number_is_not_added() {
    let swipe = swiped(&[(f64::NAN, 0.0), (-200.0, f64::INFINITY), (-120.0, 0.0)]);
    assert_eq!(swipe.step(false), Some(Step::Next));
    let broken = swiped(&[(f64::NEG_INFINITY, 0.0), (f64::NAN, f64::NAN)]);
    assert_eq!(broken.step(false), None);
}
