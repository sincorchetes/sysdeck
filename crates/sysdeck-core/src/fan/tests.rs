use super::*;

#[test]
fn a_speed_is_between_the_minimum_and_a_hundred_percent() {
    assert_eq!(check(Control::Manual(25), None), Ok(Control::Manual(25)));
    assert_eq!(check(Control::Manual(100), None), Ok(Control::Manual(100)));
    for bad in [0, 1, 24, 101, 255] {
        assert_eq!(
            check(Control::Manual(bad), None),
            Err(Refusal::OutOfRange),
            "{bad}"
        );
    }
    assert_eq!(check(Control::Automatic, None), Ok(Control::Automatic));
}

#[test]
fn nothing_is_held_by_hand_when_the_machine_is_hot_but_giving_the_fan_back_always_works() {
    assert_eq!(
        check(Control::Manual(50), Some(84.9)),
        Ok(Control::Manual(50))
    );
    assert_eq!(check(Control::Manual(50), Some(85.0)), Err(Refusal::TooHot));
    assert_eq!(
        check(Control::Manual(100), Some(99.0)),
        Err(Refusal::TooHot)
    );
    assert_eq!(
        check(Control::Automatic, Some(120.0)),
        Ok(Control::Automatic)
    );
}

#[test]
fn percent_and_pwm_go_there_and_back_and_stay_in_range() {
    assert_eq!((pwm_of(0), pwm_of(100), pwm_of(50)), (0, 255, 128));
    assert_eq!(pwm_of(200), 255);
    for percent in MIN_PERCENT..=100 {
        assert_eq!(percent_of(pwm_of(percent)), percent, "{percent}");
    }
    assert_eq!((percent_of(0), percent_of(255)), (0, 100));
}

#[test]
fn a_fan_id_is_short_and_has_only_plain_characters() {
    for good in ["nct6775:0000:00:18.3:1", "asus-1", "it8688e.2"] {
        assert!(is_fan_id(good), "{good}");
    }
    for bad in ["", "a b", "a/b", "../x", "a\n", &"x".repeat(MAX_ID + 1)] {
        assert!(!is_fan_id(bad), "{bad:?}");
    }
}

#[test]
fn a_lease_is_minutes_not_hours_and_a_fan_is_by_hand_only_when_the_chip_says_one() {
    assert!(LEASE <= Duration::from_secs(120));
    let fan = |enable| Fan {
        id: "x".into(),
        chip: "c".into(),
        hwmon: "hwmon0".into(),
        index: 1,
        rpm: None,
        enable,
        percent: None,
    };
    assert!(fan(Some(1)).by_hand());
    assert!(!fan(Some(2)).by_hand() && !fan(None).by_hand());
}
