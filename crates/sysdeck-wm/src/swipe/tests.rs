use super::*;

fn swiped(moves: &[(f64, f64)]) -> Swipe {
    let mut swipe = Swipe::new(3, Trigger::Release);
    moves.iter().for_each(|by| swipe.add(*by));
    swipe
}

#[test]
fn a_swipe_can_be_given_something_to_do_or_have_it_taken_away() {
    let mut swipes = Swipes::default();
    swipes.bind(3, Direction::Up, Action::Lock);
    swipes.bind(4, Direction::Left, Action::Close);
    assert_eq!(swipes.action(3, Direction::Up), Some(Action::Lock));
    assert!(swipes.is_ours(4));
    // What is bound again replaces what was, and does not pile up.
    swipes.bind(3, Direction::Up, Action::Float);
    assert_eq!(swipes.action(3, Direction::Up), Some(Action::Float));
    swipes.unbind(3, Direction::Up);
    assert_eq!(swipes.action(3, Direction::Up), None);
    // The other ways of the same fingers are not touched, nor those of the other fingers.
    assert_eq!(
        swipes.action(3, Direction::Left),
        Some(Action::Step(Step::Next))
    );
    assert_eq!(swipes.action(4, Direction::Left), Some(Action::Close));
    // Unbinding what is not there is nothing.
    swipes.unbind(4, Direction::Down);
    assert_eq!(swipes.action(4, Direction::Left), Some(Action::Close));
}

#[test]
fn off_leaves_every_swipe_to_the_programs() {
    let mut swipes = Swipes::default();
    swipes.bind(4, Direction::Up, Action::Lock);
    swipes.off();
    for fingers in [3, 4] {
        assert!(!swipes.is_ours(fingers), "{fingers}");
    }
    swipes.bind(4, Direction::Up, Action::Lock);
    assert!(swipes.is_ours(4) && !swipes.is_ours(3));
}

#[test]
fn the_swipe_is_done_when_the_fingers_are_lifted_unless_it_is_to_act_at_the_threshold() {
    let mut swipes = Swipes::default();
    assert_eq!(swipes.trigger(), Trigger::Release);
    swipes.set_trigger(Trigger::Threshold);
    assert_eq!(swipes.trigger(), Trigger::Threshold);
}

#[test]
fn at_the_threshold_it_is_done_once_as_soon_as_it_is_a_choice_and_not_again_when_lifted() {
    let mut swipe = Swipe::new(3, Trigger::Threshold);
    swipe.add((-60.0, 0.0));
    assert_eq!(swipe.fire(), None);
    swipe.add((-60.0, 0.0));
    assert_eq!(swipe.fire(), Some(Direction::Left));
    // Once: more movement does not do it again.
    swipe.add((-100.0, 0.0));
    assert_eq!(swipe.fire(), None);
    // And lifting the fingers does nothing more, cancelled or not.
    assert_eq!(swipe.direction(false), None);
    assert_eq!(swipe.direction(true), None);
}

#[test]
fn a_swipe_that_acts_when_lifted_never_fires_while_the_fingers_are_down() {
    let mut swipe = Swipe::new(3, Trigger::Release);
    swipe.add((-300.0, 0.0));
    assert_eq!(swipe.fire(), None);
    assert_eq!(swipe.direction(false), Some(Direction::Left));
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
    let mut swipe = Swipe::new(4, Trigger::Release);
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
