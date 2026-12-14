use super::*;

#[test]
fn a_program_holds_as_many_as_the_limit_and_the_next_one_is_past_it() {
    let budget = Budget::default();
    for _ in 0..MOST_POPUPS {
        assert!(!budget.take(Thing::Popup));
    }
    assert!(budget.take(Thing::Popup), "one more than the limit");
    assert!(budget.take(Thing::Popup), "and it stays past it");
}

#[test]
fn each_thing_has_its_own_count_and_its_own_limit() {
    let budget = Budget::default();
    for _ in 0..MOST_POPUPS.saturating_add(10) {
        budget.take(Thing::Popup);
    }
    assert!(
        !budget.take(Thing::Surface),
        "popups do not use up surfaces"
    );
    assert_eq!(budget.held(Thing::Surface), 1);
}

#[test]
fn what_is_given_back_can_be_held_again() {
    let budget = Budget::default();
    for _ in 0..MOST_POPUPS {
        budget.take(Thing::Popup);
    }
    budget.give_back(Thing::Popup);
    assert_eq!(budget.held(Thing::Popup), MOST_POPUPS - 1);
    assert!(!budget.take(Thing::Popup), "there is room for one again");
}

#[test]
fn what_went_past_the_limit_is_given_back_too() {
    // It is counted even when it is refused, so that giving it back leaves the count right.
    let budget = Budget::default();
    for _ in 0..MOST_POPUPS.saturating_add(3) {
        budget.take(Thing::Popup);
    }
    for _ in 0..MOST_POPUPS.saturating_add(3) {
        budget.give_back(Thing::Popup);
    }
    assert_eq!(budget.held(Thing::Popup), 0);
}

#[test]
fn giving_back_more_than_was_taken_leaves_none_and_never_wraps() {
    let budget = Budget::default();
    budget.give_back(Thing::Surface);
    budget.give_back(Thing::Surface);
    assert_eq!(budget.held(Thing::Surface), 0);
    assert!(!budget.take(Thing::Surface));
}

#[test]
fn a_new_client_holds_nothing() {
    let client = ClientState::default();
    assert_eq!(client.budget.held(Thing::Surface), 0);
    assert_eq!(client.budget.held(Thing::Popup), 0);
}

#[test]
fn every_kind_has_a_limit_of_its_own_and_none_uses_up_another() {
    let kinds = [
        (Thing::Surface, MOST_SURFACES),
        (Thing::Popup, MOST_POPUPS),
        (Thing::Pool, MOST_POOLS),
        (Thing::Buffer, MOST_BUFFERS),
        (Thing::Timeline, MOST_TIMELINES),
    ];
    for (thing, most) in kinds {
        let budget = Budget::default();
        for _ in 0..most {
            assert!(!budget.take(thing), "{thing:?} within its limit");
        }
        assert!(budget.take(thing), "{thing:?} past its limit");
        for (other, _) in kinds.into_iter().filter(|(other, _)| *other != thing) {
            assert_eq!(budget.held(other), 0, "{thing:?} counted as {other:?}");
        }
    }
}

#[test]
fn what_a_program_is_told_names_what_it_held_too_many_of() {
    assert_eq!(Thing::Pool.name(), "memory pools");
    assert_eq!(Thing::Timeline.name(), "timelines");
    assert_eq!(Thing::Buffer.name(), "buffers");
}
