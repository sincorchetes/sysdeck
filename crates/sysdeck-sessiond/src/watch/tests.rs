use super::*;

fn chosen() -> SessionPower {
    let mut power = SessionPower {
        low_battery: Some("hibernate".to_owned()),
        ..SessionPower::default()
    };
    power.battery.lid = Some("suspend".to_owned());
    power.mains.lid = Some("nothing".to_owned());
    power
}

fn on_battery(lid_closed: bool, charge: u8) -> Reading {
    Reading {
        supply: Supply::Battery,
        lid_closed,
        docked: false,
        charge: Some(charge),
    }
}

/// What the second reading orders after the first.
fn after(power: &SessionPower, first: Reading, second: Reading) -> Orders {
    let mut watch = Watch::default();
    watch.read(power, first);
    watch.read(power, second)
}

#[test]
fn closing_the_lid_does_what_was_chosen_for_the_supply_in_use() {
    let orders = after(&chosen(), on_battery(false, 50), on_battery(true, 50));

    assert_eq!(orders.act, Some(Action::Suspend));
    assert!(orders.hold_lid);
}

#[test]
fn a_choice_of_nothing_holds_the_lid_and_does_nothing() {
    let mains = |lid_closed| Reading {
        supply: Supply::Mains,
        ..on_battery(lid_closed, 50)
    };

    let orders = after(&chosen(), mains(false), mains(true));

    assert_eq!(
        orders,
        Orders {
            hold_lid: true,
            hold_power_key: false,
            act: None,
            low_battery: None,
        }
    );
}

#[test]
fn with_nothing_chosen_the_lid_is_left_to_the_system() {
    let orders = after(
        &SessionPower::default(),
        on_battery(false, 50),
        on_battery(true, 50),
    );

    assert_eq!(
        orders,
        Orders {
            hold_lid: false,
            hold_power_key: false,
            act: None,
            low_battery: None,
        }
    );
}

#[test]
fn the_power_key_is_held_only_for_a_supply_with_a_choice() {
    let mut power = SessionPower::default();
    power.battery.power_button = Some("suspend".to_owned());

    let mains = Reading {
        supply: Supply::Mains,
        ..on_battery(false, 50)
    };

    let unplugged = Watch::default().read(&power, on_battery(false, 50));
    let plugged = Watch::default().read(&power, mains);

    assert!(unplugged.hold_power_key);
    assert!(!plugged.hold_power_key);
}

#[test]
fn what_is_found_at_the_start_is_not_acted_on() {
    let orders = Watch::default().read(&chosen(), on_battery(true, 3));

    assert_eq!(orders.act, None);
}

#[test]
fn a_lid_that_stays_closed_is_acted_on_once() {
    let orders = after(&chosen(), on_battery(true, 50), on_battery(true, 50));

    assert_eq!(orders.act, None);
}

#[test]
fn a_docked_machine_ignores_its_lid() {
    let docked = Reading {
        docked: true,
        ..on_battery(true, 50)
    };

    assert_eq!(after(&chosen(), on_battery(false, 50), docked).act, None);
}

#[test]
fn a_battery_that_becomes_low_is_acted_on() {
    let orders = after(&chosen(), on_battery(false, 16), on_battery(false, 15));

    assert_eq!(orders.act, Some(Action::Hibernate));
    assert_eq!(orders.low_battery, Some(15));
}

#[test]
fn a_low_charge_on_the_mains_is_not() {
    let charging = |charge| Reading {
        supply: Supply::Mains,
        ..on_battery(false, charge)
    };

    assert_eq!(after(&chosen(), charging(16), charging(15)).act, None);
}

#[test]
fn a_lid_that_was_opened_again_no_longer_holds() {
    let orders = after(&chosen(), on_battery(false, 50), on_battery(true, 50));

    assert!(orders.still_holds(&on_battery(true, 50)));
    assert!(!orders.still_holds(&on_battery(false, 50)));
    let docked = Reading {
        docked: true,
        ..on_battery(true, 50)
    };
    assert!(!orders.still_holds(&docked));
}

#[test]
fn a_charger_plugged_in_means_a_low_battery_no_longer_holds() {
    let orders = after(&chosen(), on_battery(false, 16), on_battery(false, 15));
    assert_eq!(orders.act, Some(Action::Hibernate));

    assert!(orders.still_holds(&on_battery(false, 15)));
    let mains = Reading {
        supply: Supply::Mains,
        ..on_battery(false, 15)
    };
    assert!(!orders.still_holds(&mains));
}

#[test]
fn an_order_to_do_nothing_always_holds() {
    let orders = after(&chosen(), on_battery(false, 50), on_battery(false, 50));

    assert_eq!(orders.act, None);
    assert!(orders.still_holds(&on_battery(true, 50)));
}
