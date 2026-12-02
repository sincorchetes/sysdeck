use zbus::Variant;

use super::*;

fn var<'a, T: Into<Variant<'a>>>(value: T) -> OwnedVariant {
    OwnedVariant::try_from(value.into()).unwrap()
}

fn props(pairs: Vec<(&str, OwnedVariant)>) -> Properties {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn profile(name: &str, driver: &str) -> Properties {
    props(vec![("Profile", var(name)), ("Driver", var(driver))])
}

#[test]
fn the_profiles_are_read_with_their_drivers_and_a_bad_name_is_left_out() {
    let found = profiles(&[
        profile("performance", "amd_pstate"),
        profile("Not A Name", "x"),
        profile("balanced", "amd_pstate"),
        props(vec![("Driver", var("no name"))]),
    ]);
    let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["performance", "balanced"]);
    assert_eq!(found[0].driver, "amd_pstate");
}

#[test]
fn no_more_profiles_than_the_most_are_taken() {
    let many: Vec<Properties> = (0..20).map(|_| profile("balanced", "d")).collect();
    assert_eq!(profiles(&many).len(), MAX_PROFILES);
}

#[test]
fn a_profile_name_is_lowercase_letters_and_dashes() {
    for good in ["balanced", "power-saver", "performance"] {
        assert!(is_profile_name(good));
    }
    for bad in ["", "Balanced", "a b", "a/b", "x1", &"a".repeat(40)] {
        assert!(!is_profile_name(bad), "{bad:?}");
    }
}

#[test]
fn a_hold_says_who_asked_and_why_and_is_cleaned() {
    let found = holds(&[props(vec![
        ("Profile", var("performance")),
        ("ApplicationId", var("org.game\u{1b}")),
        ("Reason", var("Playing")),
    ])]);
    assert_eq!(found[0].application, "org.game?");
    assert_eq!(
        (found[0].profile.as_str(), found[0].reason.as_str()),
        ("performance", "Playing")
    );
    let many: Vec<Properties> = (0..50).map(|_| props(vec![])).collect();
    assert_eq!(holds(&many).len(), crate::model::MAX_HOLDS);
}

fn device(kind: u32, present: bool, state: u32, percentage: f64) -> Properties {
    props(vec![
        ("Type", var(kind)),
        ("IsPresent", var(present)),
        ("State", var(state)),
        ("Percentage", var(percentage)),
        ("TimeToEmpty", var(7800_i64)),
        ("TimeToFull", var(1800_i64)),
        ("EnergyRate", var(8.25_f64)),
        ("Capacity", var(91.4_f64)),
        ("Model", var("BAT0")),
    ])
}

#[test]
fn a_battery_discharging_says_how_long_is_left_what_it_draws_and_its_health() {
    let found = battery(&device(2, true, 2, 67.4)).unwrap();
    assert_eq!(found.percentage, 67);
    assert_eq!(found.charge, Charge::Discharging);
    assert_eq!(found.minutes, Some(130));
    assert_eq!(found.milliwatts, Some(8250));
    assert_eq!(found.health, Some(91));
}

#[test]
fn a_battery_charging_says_how_long_until_it_is_full() {
    let found = battery(&device(2, true, 1, 50.0)).unwrap();
    assert_eq!((found.charge, found.minutes), (Charge::Charging, Some(30)));
    let full = battery(&device(2, true, 4, 100.0)).unwrap();
    assert_eq!((full.charge, full.minutes), (Charge::Full, None));
}

#[test]
fn what_is_not_a_battery_or_is_not_there_is_not_one() {
    assert!(
        battery(&device(1, true, 2, 50.0)).is_none(),
        "a line power supply"
    );
    assert!(battery(&device(2, false, 2, 50.0)).is_none(), "not present");
    assert!(battery(&props(vec![])).is_none());
}

#[test]
fn numbers_that_cannot_be_right_are_kept_inside_what_they_can_mean() {
    let wild = battery(&device(2, true, 2, 250.0)).unwrap();
    assert_eq!(wild.percentage, 100);
    let mut odd = device(2, true, 2, f64::NAN);
    odd.insert("EnergyRate".into(), var(1.0e9_f64));
    odd.insert("TimeToEmpty".into(), var(-5_i64));
    let found = battery(&odd).unwrap();
    assert_eq!(
        (found.percentage, found.milliwatts, found.minutes),
        (0, None, None)
    );
}

#[test]
fn the_batteries_are_the_batteries_among_the_devices_and_not_too_many() {
    let devices: Vec<Properties> = (0..10).map(|_| device(2, true, 2, 50.0)).collect();
    assert_eq!(batteries(&devices).len(), MAX_BATTERIES);
    let mixed = [device(1, true, 2, 0.0), device(2, true, 2, 40.0)];
    assert_eq!(batteries(&mixed).len(), 1);
}

#[test]
fn the_states_of_upower_are_told_apart() {
    assert_eq!(charge(1), Charge::Charging);
    assert_eq!(charge(5), Charge::Charging);
    assert_eq!(charge(2), Charge::Discharging);
    assert_eq!(charge(3), Charge::Empty);
    assert_eq!(charge(4), Charge::Full);
    assert_eq!(charge(0), Charge::Unknown);
}
