use super::*;

fn wished() -> Wish {
    Wish {
        night: NightLight {
            enabled: true,
            day: Kelvin::new(6000),
            night: Kelvin::new(3500),
            from: 21 * 60 + 30,
            to: 7 * 60 + 5,
            transition: 45,
        },
        profiles: vec![
            Profile {
                monitor: "DP-1".into(),
                path: "/home/u/a.icc".into(),
            },
            Profile {
                monitor: "HDMI-A-1".into(),
                path: "/home/u/my profile.icc".into(),
            },
        ],
    }
}

#[test]
fn what_is_written_is_read_back() {
    assert_eq!(parse(&render(&wished())), wished());
    assert_eq!(parse(&render(&Wish::default())), Wish::default());
}

#[test]
fn an_empty_file_wants_nothing() {
    assert_eq!(parse(""), Wish::default());
    assert!(!parse("# only a comment\n\n").night.enabled);
}

#[test]
fn each_line_is_read_on_its_own() {
    let wish =
        parse("night = on\n  day=5000  \nwarm = 2500\nfrom = 20:15\nto=6:00\ntransition = 10");
    assert!(wish.night.enabled);
    assert_eq!(wish.night.day.get(), 5000);
    assert_eq!(wish.night.night.get(), 2500);
    assert_eq!((wish.night.from, wish.night.to), (20 * 60 + 15, 6 * 60));
    assert_eq!(wish.night.transition, 10);
}

#[test]
fn a_later_line_can_turn_it_off_and_the_clock_ends_at_23_59() {
    assert!(!parse("night = on\nnight = off").night.enabled);
    assert!(parse("night = off\nnight = on").night.enabled);
    assert_eq!(parse("to = 23:59").night.to, 23 * 60 + 59);
    assert_eq!(parse("to = 00:00").night.to, 0);
    let kept = Wish::default().night;
    assert_eq!(parse("to = 24:00").night.to, kept.to);
    assert_eq!(parse("from = 24:00").night.from, kept.from);
    assert_eq!(parse("from = 10:60").night.from, kept.from);
}

#[test]
fn what_makes_no_sense_leaves_the_rest_as_it_was() {
    let kept = Wish::default().night;
    let wish = parse(
        "night = maybe\nday = hot\nwarm = -3\nfrom = 25:00\nto = 12:60\nto = noon\nfrom 22:00\n= 5\nunknown = 1",
    );
    assert_eq!(wish.night, kept);
    assert!(wish.profiles.is_empty());
}

#[test]
fn the_temperature_and_the_change_are_kept_within_their_limits() {
    let wish = parse("day = 65535\nwarm = 0\ntransition = 65535");
    assert_eq!(wish.night.day.get(), 10_000);
    assert_eq!(wish.night.night.get(), 1000);
    assert_eq!(wish.night.transition, MAX_TRANSITION);
    assert_eq!(parse("transition = 720").night.transition, 720);
    assert_eq!(parse("transition = 721").night.transition, 720);
}

#[test]
fn a_profile_is_for_a_monitor_by_the_name_of_its_connector() {
    let wish = parse("profile DP-1 = /a.icc\nprofile DP-2 = /b.icc\nprofile DP-1 = /c.icc");
    assert_eq!(wish.profile_of("DP-1"), Some("/c.icc"));
    assert_eq!(wish.profile_of("DP-2"), Some("/b.icc"));
    assert_eq!(wish.profile_of("DP-3"), None);
    assert_eq!(wish.profiles.len(), 2);
}

#[test]
fn a_profile_that_is_not_a_name_and_an_absolute_path_is_left_out() {
    let long_name = format!("profile {} = /a.icc", "n".repeat(MAX_NAME + 1));
    let long_path = format!("profile DP-1 = /{}", "p".repeat(MAX_PATH));
    for line in [
        "profile = /a.icc",
        "profile DP 1 = /a.icc",
        "profile DP-1 = relative.icc",
        "profile DP-1 = ",
        "profile DP-1 = /a\u{7}.icc",
        "profilefoo = /a.icc",
        long_name.as_str(),
        long_path.as_str(),
    ] {
        assert!(parse(line).profiles.is_empty(), "{line:?}");
    }
    let at_the_limit = format!(
        "profile {} = /{}",
        "n".repeat(MAX_NAME),
        "p".repeat(MAX_PATH - 1)
    );
    assert_eq!(parse(&at_the_limit).profiles.len(), 1);
}

#[test]
fn the_profiles_and_the_lines_that_are_kept_are_bounded() {
    let many: String = (0..MAX_PROFILES + 5)
        .map(|n| format!("profile M{n} = /a.icc\n"))
        .collect();
    assert_eq!(parse(&many).profiles.len(), MAX_PROFILES);
    // One that is already there is still replaced when there is no room for another.
    let replaced = format!("{many}profile M0 = /other.icc\n");
    assert_eq!(parse(&replaced).profile_of("M0"), Some("/other.icc"));
    assert_eq!(parse(&replaced).profiles.len(), MAX_PROFILES);
    let late = format!("{}night = on\n", "#\n".repeat(MAX_LINES));
    assert!(!parse(&late).night.enabled);
    let last = format!("{}night = on\n", "#\n".repeat(MAX_LINES - 1));
    assert!(parse(&last).night.enabled);
}

#[test]
fn a_clock_is_read_and_written_as_hours_and_minutes() {
    assert_eq!(parse_clock("6:05"), Some(6 * 60 + 5));
    assert_eq!(parse_clock(" 23 : 59 "), Some(23 * 60 + 59));
    for bad in ["", "6", "24:00", "10:60", "a:b", "-1:00", "6:5:1"] {
        assert_eq!(parse_clock(bad), None, "{bad:?}");
    }
    assert_eq!(format_clock(0), "00:00");
    assert_eq!(format_clock(6 * 60 + 5), "06:05");
    assert_eq!(format_clock(23 * 60 + 59), "23:59");
    assert_eq!(format_clock(24 * 60 + 61), "01:01");
}

#[test]
fn the_times_are_written_as_a_clock() {
    let text = render(&wished());
    assert!(
        text.contains("from = 21:30\n") && text.contains("to = 07:05\n"),
        "{text}"
    );
    let wild = Wish {
        night: NightLight {
            from: u16::MAX,
            ..NightLight::default()
        },
        ..Wish::default()
    };
    // A time past the day is written as the time it is on the day after.
    assert!(render(&wild).contains(&format!("from = {:02}:", u16::MAX / 60 % 24)));
}
