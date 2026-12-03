use super::*;

#[test]
fn escape_sequences_and_control_characters_never_reach_the_screen() {
    for (raw, clean_text) in [
        ("plain", "plain"),
        ("\u{1b}[31mred\u{1b}[0m", "red"),
        ("\u{1b}[2J\u{1b}[Hgone", "gone"),
        ("a\u{1b}]0;the title\u{7}b", "ab"),
        ("a\u{1b}]52;c;AAAA\u{1b}\\b", "ab"),
        ("tab\there\nline\rend", "tab here line end"),
        ("bell\u{7}x", "bell\u{fffd}x"),
        ("\u{1b}", ""),
        ("\u{1b}[", ""),
        ("\u{1b}]never ends", ""),
        ("caf\u{e9} \u{1f4bb}", "caf\u{e9} \u{1f4bb}"),
    ] {
        assert_eq!(clean(raw.as_bytes(), 100), clean_text, "{raw:?}");
    }
}

#[test]
fn what_is_not_text_is_made_into_text_and_every_text_is_cut() {
    assert_eq!(clean(&[0xff, b'a', 0xfe], 10), "\u{fffd}a\u{fffd}");
    assert_eq!(clean("x".repeat(500).as_bytes(), 20).chars().count(), 20);
    assert_eq!(clean(b"", 5), "");
    assert_eq!(clean(b"abc", 0), "");
}

#[test]
fn the_priority_is_a_digit_and_anything_else_is_plain_information() {
    assert_eq!(Priority::of(Some(b"3")), Priority(3));
    assert_eq!(Priority::of(Some(b"7")), Priority(7));
    for odd in [
        Some(b"8".as_slice()),
        Some(b"34"),
        Some(b""),
        Some(b"x"),
        None,
    ] {
        assert_eq!(Priority::of(odd), Priority::INFO, "{odd:?}");
    }
    assert_eq!(Priority(0).word(), "emerg");
    assert_eq!(Priority(4).word(), "warn");
    assert_eq!(Priority(200).word(), "debug");
}

#[test]
fn the_levels_and_the_windows_go_round() {
    let mut level = Level::All;
    for _ in 0..Level::ALL.len() {
        level = level.next();
    }
    assert_eq!(level, Level::All);
    assert_eq!(Level::All.priorities(), None);
    assert_eq!(Level::Error.priorities(), Some(0..=3));
    assert_eq!(Level::Info.priorities(), Some(0..=6));
    let mut window = Window::Hour;
    for _ in 0..Window::ALL.len() {
        window = window.next();
    }
    assert_eq!(window, Window::Hour);
    assert_eq!(Window::Day.seconds(), Some(86_400));
    assert_eq!(Window::Forever.seconds(), None);
}

#[test]
fn what_is_shown_by_default_is_the_info_of_this_boot_over_a_day() {
    let f = Filter::default();
    assert_eq!(
        (f.level, f.boot, f.window),
        (Level::Info, Boot::Current, Window::Day)
    );
    assert!(f.unit.is_none() && f.text.is_none());
}

#[test]
fn a_trouble_says_what_it_is() {
    assert!(Trouble::Unreadable.to_string().contains("may read"));
    assert_eq!(Trouble::Other("x".into()).to_string(), "x");
}
