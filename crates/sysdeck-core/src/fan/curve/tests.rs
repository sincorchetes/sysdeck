use super::*;

fn curve() -> Curve {
    Curve::new(vec![(40.0, 30), (60.0, 50), (80.0, 100)]).unwrap()
}

#[test]
fn a_curve_is_two_to_eight_points_of_rising_temperature_and_speed() {
    assert_eq!(Curve::new(vec![(40.0, 30)]), Err(Problem::Points));
    assert_eq!(Curve::new(vec![(40.0, 30); 9]), Err(Problem::Points));
    for bad in [
        vec![(40.0, 30), (40.0, 40)],
        vec![(60.0, 30), (40.0, 40)],
        vec![(10.0, 30), (40.0, 40)],
        vec![(40.0, 30), (101.0, 40)],
        vec![(40.0, 30), (f64::NAN, 40)],
    ] {
        assert_eq!(
            Curve::new(bad.clone()),
            Err(Problem::Temperatures),
            "{bad:?}"
        );
    }
    for bad in [
        vec![(40.0, 24), (50.0, 40)],
        vec![(40.0, 30), (50.0, 101)],
        vec![(40.0, 60), (50.0, 40)],
    ] {
        assert_eq!(Curve::new(bad.clone()), Err(Problem::Speeds), "{bad:?}");
    }
    assert!(
        Curve::new(vec![(40.0, 30), (50.0, 30)]).is_ok(),
        "a flat part is fine"
    );
}

#[test]
fn the_speed_is_the_first_below_and_the_last_above_and_a_straight_line_between() {
    let curve = curve();
    assert_eq!((curve.percent_at(10.0), curve.percent_at(40.0)), (30, 30));
    assert_eq!(curve.percent_at(50.0), 40);
    assert_eq!(curve.percent_at(60.0), 50);
    assert_eq!(curve.percent_at(70.0), 75);
    assert_eq!(
        (curve.percent_at(80.0), curve.percent_at(120.0)),
        (100, 100)
    );
}

#[test]
fn a_hotter_machine_never_gets_a_slower_fan_and_no_speed_leaves_the_range() {
    let curve = curve();
    let mut last = 0;
    for tenth in 0..1200 {
        let percent = curve.percent_at(f64::from(tenth) / 10.0);
        assert!(
            percent >= last && (MIN_PERCENT..=100).contains(&percent),
            "{tenth}"
        );
        last = percent;
    }
}

#[test]
fn the_presets_are_curves_that_pass_the_rules_and_all_reach_the_top_before_the_guard() {
    for name in PRESETS {
        let curve = preset(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(curve.percent_at(super::super::HOT - 0.1), 100, "{name}");
        assert!(curve.percent_at(20.0) >= MIN_PERCENT, "{name}");
    }
    assert!(preset("nonsense").is_none() && preset("").is_none());
    assert!(
        preset("quiet").unwrap().percent_at(55.0) < preset("performance").unwrap().percent_at(55.0)
    );
}

#[test]
fn the_follower_asks_at_once_the_first_time_and_goes_faster_without_waiting() {
    let curve = curve();
    let mut follower = Follower::default();
    assert_eq!(follower.next(&curve, 50.0), Some(40));
    assert_eq!(follower.next(&curve, 50.0), None, "nothing changed");
    assert_eq!(
        follower.next(&curve, 51.0),
        Some(41),
        "a little hotter is a little faster"
    );
}

#[test]
fn the_follower_only_slows_down_when_it_is_worth_it() {
    let curve = curve();
    let mut follower = Follower::default();
    follower.next(&curve, 60.0);
    assert_eq!(
        follower.next(&curve, 59.0),
        None,
        "2 percent less is not worth it"
    );
    assert_eq!(follower.next(&curve, 55.0), Some(45), "5 percent less is");
}

#[test]
fn after_forgetting_the_next_reading_asks_again() {
    let curve = curve();
    let mut follower = Follower::default();
    follower.next(&curve, 50.0);
    follower.forget();
    assert_eq!(follower.next(&curve, 50.0), Some(40));
}
