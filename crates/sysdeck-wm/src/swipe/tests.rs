use super::*;

fn swiped(moves: &[(f64, f64)]) -> Swipe {
    let mut swipe = Swipe::new(3);
    moves.iter().for_each(|by| swipe.add(*by));
    swipe
}

#[test]
fn out_of_the_box_only_three_fingers_are_the_compositors() {
    let swipes = Swipes::default();
    assert!(swipes.is_ours(3));
    for fingers in [0, 1, 2, 4, 5] {
        assert!(!swipes.is_ours(fingers), "{fingers}");
    }
}

#[test]
fn out_of_the_box_left_brings_the_next_workspace_and_right_the_previous() {
    let swipes = Swipes::default();
    assert_eq!(
        swipes.action(3, Direction::Left),
        Some(Action::Step(Step::Next))
    );
    assert_eq!(
        swipes.action(3, Direction::Right),
        Some(Action::Step(Step::Previous))
    );
    // Up and down have nothing to do, and no other number of fingers has anything.
    assert_eq!(swipes.action(3, Direction::Up), None);
    assert_eq!(swipes.action(3, Direction::Down), None);
    assert_eq!(swipes.action(4, Direction::Left), None);
}

#[test]
fn the_way_of_a_swipe_is_the_side_it_went_along_in_the_four_directions() {
    let way = |by| swiped(&[by]).direction(false);
    assert_eq!(way((-60.0, 1.0)), None);
    assert_eq!(way((-120.0, 1.0)), Some(Direction::Left));
    assert_eq!(way((120.0, -2.0)), Some(Direction::Right));
    assert_eq!(way((3.0, -120.0)), Some(Direction::Up));
    assert_eq!(way((-3.0, 120.0)), Some(Direction::Down));
}

#[test]
fn a_swipe_is_the_sum_of_its_movements() {
    assert_eq!(
        swiped(&[(-60.0, 1.0), (-60.0, -2.0)]).direction(false),
        Some(Direction::Left)
    );
    assert_eq!(
        swiped(&[(70.0, 0.0), (40.0, 3.0)]).direction(false),
        Some(Direction::Right)
    );
    assert_eq!(
        swiped(&[(0.0, -60.0), (1.0, -60.0)]).direction(false),
        Some(Direction::Up)
    );
}

#[test]
fn a_swipe_that_did_not_go_far_enough_or_straight_or_was_cancelled_goes_nowhere() {
    let way = |by| swiped(&[by]).direction(false);
    assert_eq!(way((-99.0, 0.0)), None);
    assert_eq!(way((-100.0, 0.0)), Some(Direction::Left));
    assert_eq!(way((0.0, 99.0)), None);
    assert_eq!(way((0.0, 100.0)), Some(Direction::Down));
    // Along must be more than twice across.
    assert_eq!(way((-150.0, 75.0)), None);
    assert_eq!(way((-150.0, 74.0)), Some(Direction::Left));
    assert_eq!(way((-150.0, -75.0)), None);
    assert_eq!(way((75.0, -150.0)), None);
    assert_eq!(way((74.0, -150.0)), Some(Direction::Up));
    // A cancelled swipe does nothing, however far it went; and one that did not move nowhere.
    assert_eq!(swiped(&[(-300.0, 0.0)]).direction(true), None);
    assert_eq!(swiped(&[(0.0, 300.0)]).direction(true), None);
    assert_eq!(swiped(&[]).direction(false), None);
}

#[test]
fn the_way_can_be_seen_before_the_fingers_are_lifted() {
    let mut swipe = Swipe::new(4);
    swipe.add((-50.0, 0.0));
    assert_eq!(swipe.reached(), None);
    swipe.add((-60.0, 0.0));
    assert_eq!(swipe.reached(), Some(Direction::Left));
    // Cancelled, it is not a swipe at all, and the fingers it had are kept.
    assert_eq!(swipe.direction(true), None);
    assert_eq!(swipe.fingers(), 4);
}

#[test]
fn what_is_not_a_number_is_not_added() {
    let swipe = swiped(&[(f64::NAN, 0.0), (-200.0, f64::INFINITY), (-120.0, 0.0)]);
    assert_eq!(swipe.direction(false), Some(Direction::Left));
    let broken = swiped(&[(f64::NEG_INFINITY, 0.0), (f64::NAN, f64::NAN)]);
    assert_eq!(broken.direction(false), None);
}
