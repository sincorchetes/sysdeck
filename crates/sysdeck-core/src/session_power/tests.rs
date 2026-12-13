use super::*;

fn choices(idle: &str, idle_minutes: u16, lock_minutes: u16) -> Choices {
    Choices {
        lid: None,
        idle: Some(idle.to_owned()),
        idle_minutes: Some(idle_minutes),
        lock_minutes: Some(lock_minutes),
        dim_minutes: None,
        power_button: None,
    }
}

#[test]
fn the_power_button_is_an_action_and_an_unknown_one_is_dropped() {
    let mut power = SessionPower::default();
    power.battery.power_button = Some("suspend".to_owned());
    power.mains.power_button = Some("reboot".to_owned());
    let power = power.sanitized();
    assert_eq!(power.battery.power_button_action(), Some(Action::Suspend));
    assert_eq!(power.mains.power_button_action(), None);
    assert_eq!(power.mains.power_button, None);
}

#[test]
fn a_chosen_dim_time_replaces_the_one_before_the_lock() {
    let mut chosen = choices("nothing", 30, 10);
    chosen.dim_minutes = Some(3);
    assert_eq!(
        chosen.idle_steps(),
        [step(3, IdleThen::Dim), step(10, IdleThen::Lock)]
    );
    let only_dim = Choices {
        dim_minutes: Some(2),
        ..Choices::default()
    };
    assert_eq!(only_dim.idle_steps(), [step(2, IdleThen::Dim)]);
}

#[test]
fn a_dim_time_of_zero_is_never_even_with_a_lock() {
    let mut chosen = choices("nothing", 30, 10);
    chosen.dim_minutes = Some(0);
    assert_eq!(chosen.idle_steps(), [step(10, IdleThen::Lock)]);
}

#[test]
fn a_dim_time_longer_than_a_day_is_dropped_and_zero_is_kept() {
    let power = |m| {
        let mut power = SessionPower::default();
        power.mains.dim_minutes = Some(m);
        power.sanitized().mains.dim_minutes
    };
    assert_eq!(power(0), Some(0));
    assert_eq!(power(MAX_MINUTES), Some(MAX_MINUTES));
    assert_eq!(power(MAX_MINUTES + 1), None);
}

fn step(minutes: u32, then: IdleThen) -> IdleStep {
    IdleStep {
        seconds: minutes * 60,
        then,
    }
}

/// The dimming that comes `DIM_LEAD_SECONDS` before a lock after `minutes`.
fn dim_before_lock_at(minutes: u32) -> IdleStep {
    IdleStep {
        seconds: minutes * 60 - DIM_LEAD_SECONDS,
        then: IdleThen::Dim,
    }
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
        [
            dim_before_lock_at(5),
            step(5, IdleThen::Lock),
            step(30, suspend)
        ]
    );
    assert_eq!(
        choices("suspend", 5, 30).idle_steps(),
        [
            step(5, suspend),
            dim_before_lock_at(30),
            step(30, IdleThen::Lock)
        ]
    );
}

#[test]
fn the_screen_is_dimmed_only_before_a_lock_and_never_before_the_first_second() {
    assert_eq!(DIM_LEAD_SECONDS, 30);
    let lock_in_a_minute = choices("nothing", 30, 1).idle_steps();
    assert_eq!(
        lock_in_a_minute,
        [
            IdleStep {
                seconds: 30,
                then: IdleThen::Dim
            },
            step(1, IdleThen::Lock)
        ]
    );
    let only_suspend = Choices {
        idle: Some("suspend".to_owned()),
        idle_minutes: Some(5),
        ..Choices::default()
    };
    assert_eq!(
        only_suspend.idle_steps(),
        [step(5, IdleThen::Do(Action::Suspend))]
    );
}

#[test]
fn when_both_are_due_at_once_the_screen_is_locked_first() {
    let steps = choices("hibernate", 10, 10).idle_steps();

    assert_eq!(steps[0].then, IdleThen::Dim);
    assert_eq!(steps[1].then, IdleThen::Lock);
    assert_eq!(steps[2].then, IdleThen::Do(Action::Hibernate));
}

#[test]
fn an_idle_action_of_nothing_or_with_no_time_is_no_step() {
    assert_eq!(
        choices("nothing", 30, 5).idle_steps(),
        [dim_before_lock_at(5), step(5, IdleThen::Lock)]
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
