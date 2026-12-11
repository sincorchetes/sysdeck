use super::*;

fn choices(idle: &str, idle_minutes: u16, lock_minutes: u16) -> Choices {
    Choices {
        lid: None,
        idle: Some(idle.to_owned()),
        idle_minutes: Some(idle_minutes),
        lock_minutes: Some(lock_minutes),
    }
}

fn step(minutes: u16, then: IdleThen) -> IdleStep {
    IdleStep { minutes, then }
}

#[test]
fn every_action_is_found_by_its_key_and_nothing_else_is() {
    for action in Action::ALL {
        assert_eq!(Action::from_key(action.key()), Some(action));
    }
    assert_eq!(Action::from_key("reboot"), None);
}

#[test]
fn idle_steps_come_soonest_first() {
    let suspend = IdleThen::Do(Action::Suspend);
    assert_eq!(
        choices("suspend", 30, 5).idle_steps(),
        [step(5, IdleThen::Lock), step(30, suspend)]
    );
    assert_eq!(
        choices("suspend", 5, 30).idle_steps(),
        [step(5, suspend), step(30, IdleThen::Lock)]
    );
}

#[test]
fn when_both_are_due_at_once_the_screen_is_locked_first() {
    let steps = choices("hibernate", 10, 10).idle_steps();

    assert_eq!(steps[0].then, IdleThen::Lock);
}

#[test]
fn an_idle_action_of_nothing_or_with_no_time_is_no_step() {
    assert_eq!(
        choices("nothing", 30, 5).idle_steps(),
        [step(5, IdleThen::Lock)]
    );
    let no_time = Choices {
        idle: Some("suspend".to_owned()),
        ..Choices::default()
    };
    assert!(no_time.idle_steps().is_empty());
}

#[test]
fn each_supply_has_its_own_choices() {
    let mut power = SessionPower::default();
    power.mains.lid = Some("nothing".to_owned());
    power.battery.lid = Some("suspend".to_owned());

    assert_eq!(power.on(Supply::Mains).lid_action(), Some(Action::Nothing));
    assert_eq!(
        power.on(Supply::Battery).lid_action(),
        Some(Action::Suspend)
    );
}

#[test]
fn a_low_battery_is_acted_on_only_when_the_threshold_is_crossed() {
    let power = SessionPower {
        low_battery: Some("hibernate".to_owned()),
        ..SessionPower::default()
    };

    assert_eq!(power.on_charge_change(16, 15), Some(Action::Hibernate));
    assert_eq!(power.on_charge_change(40, 3), Some(Action::Hibernate));
    assert_eq!(power.on_charge_change(15, 14), None);
    assert_eq!(power.on_charge_change(17, 16), None);
    assert_eq!(power.on_charge_change(14, 16), None);
}

#[test]
fn a_low_battery_does_nothing_unless_an_action_was_chosen() {
    assert_eq!(SessionPower::default().on_charge_change(16, 15), None);
}

#[test]
fn unknown_actions_and_impossible_times_are_dropped() {
    let power = SessionPower {
        low_battery: Some("explode".to_owned()),
        mains: choices("rm -rf", 0, MAX_MINUTES + 1),
        battery: choices("suspend", 1, MAX_MINUTES),
    }
    .sanitized();

    assert_eq!(power.low_battery, None);
    assert_eq!(power.mains, Choices::default());
    assert_eq!(power.battery, choices("suspend", 1, MAX_MINUTES));
}

#[test]
fn a_default_time_to_lock_fills_only_what_was_not_chosen() {
    let mut power = SessionPower::default();
    power.mains.lock_minutes = Some(30);

    let locking = power.clone().locking_after(Some(10));

    assert_eq!(locking.mains.lock_minutes, Some(30));
    assert_eq!(locking.battery.lock_minutes, Some(10));
    assert_eq!(power.clone().locking_after(None), power);
    assert_eq!(power.locking_after(Some(0)).battery.lock_minutes, None);
}

#[test]
fn the_longest_wait_is_a_day_and_nothing_chosen_is_unset() {
    assert_eq!(MAX_MINUTES, 1440);
    assert!(SessionPower::default().is_unset());
    assert!(!SessionPower::default().locking_after(Some(1)).is_unset());
}
