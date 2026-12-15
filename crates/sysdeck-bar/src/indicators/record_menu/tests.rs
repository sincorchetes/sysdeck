use super::*;

fn window(id: &str, title: &str) -> Window {
    Window {
        id: id.to_owned(),
        title: title.to_owned(),
    }
}

fn targets(screens: &[&str], windows: &[Window]) -> Targets {
    Targets {
        screens: screens.iter().map(|name| (*name).to_owned()).collect(),
        windows: windows.to_vec(),
    }
}

fn ids(root: &Entry) -> Vec<i32> {
    root.children.iter().map(|e| e.id).collect()
}

fn pins_of(targets: &Targets) -> Pins {
    build(None, false, targets).1
}

#[test]
fn the_time_is_minutes_and_seconds_and_hours_when_there_are_any() {
    assert_eq!(elapsed(0), "0:00");
    assert_eq!(elapsed(5), "0:05");
    assert_eq!(elapsed(125), "2:05");
    assert_eq!(elapsed(3599), "59:59");
    assert_eq!(elapsed(3725), "1:02:05");
    assert_eq!(elapsed(36_000), "10:00:00");
}

#[test]
fn with_one_screen_and_no_windows_listed_it_asks_what_to_record_directly() {
    let (root, _) = build(None, false, &targets(&["eDP-1"], &[]));
    assert_eq!(
        ids(&root),
        [
            SCREEN,
            AREA,
            WINDOW,
            0,
            SCREEN_SOUND,
            AREA_SOUND,
            WINDOW_SOUND
        ]
    );
    assert!(root.children.iter().all(|e| e.children.is_empty()));
}

#[test]
fn with_several_screens_and_windows_those_are_chosen_in_a_submenu_that_starts_with_the_default() {
    let all = targets(
        &["DP-1", "HDMI-A-1"],
        &[window("w1", "Terminal"), window("w2", "")],
    );
    let (root, pins) = build(None, false, &all);
    let screen = &root.children[0];
    assert_eq!(
        screen.children.iter().map(|e| e.id).collect::<Vec<_>>(),
        [SCREEN, 300, 301]
    );
    assert_eq!(screen.children[1].label, "DP-1");
    let window = &root.children[2];
    assert_eq!(
        window.children.iter().map(|e| e.id).collect::<Vec<_>>(),
        [WINDOW, 302, 303]
    );
    assert_eq!(window.children[1].label, "Terminal");
    assert_eq!(window.children[2].label, "(untitled)");
    assert_eq!(
        pins,
        Pins::Names(vec![
            "screen:DP-1".into(),
            "screen:HDMI-A-1".into(),
            "window:w1".into(),
            "window:w2".into()
        ])
    );
}

#[test]
fn the_group_with_sound_names_the_same_things_by_other_ids() {
    let all = targets(&["DP-1", "HDMI-A-1"], &[window("w1", "Terminal")]);
    let (root, _) = build(None, false, &all);
    let with_sound = &root.children[4];
    assert_eq!(
        with_sound.children.iter().map(|e| e.id).collect::<Vec<_>>(),
        [SCREEN_SOUND, 1300, 1301]
    );
    assert_eq!(root.children[6].children[1].id, 1302);
}

#[test]
fn while_recording_it_only_offers_to_stop_with_the_time_and_to_pause() {
    let (root, pins) = build(
        Some((1_000, 1_125)),
        false,
        &targets(&["DP-1", "DP-2"], &[]),
    );
    assert_eq!(ids(&root), [STOP, PAUSE]);
    assert_eq!(pins, Pins::None);
    assert!(
        root.children[0].label.ends_with("2:05"),
        "{}",
        root.children[0].label
    );
    let (resumed, _) = build(Some((1_000, 1_125)), true, &targets(&[], &[]));
    assert_ne!(root.children[1].label, resumed.children[1].label);
}

#[test]
fn a_clock_that_went_back_shows_no_time_and_not_a_panic() {
    let (root, _) = build(Some((2_000, 1_000)), false, &targets(&[], &[]));
    assert!(root.children[0].label.ends_with("0:00"));
}

#[test]
fn a_title_that_is_not_ours_is_cut_and_has_no_control_characters() {
    let long = window("w1", &("w".repeat(300) + "\u{1b}[2J"));
    let (root, _) = build(None, false, &targets(&["DP-1"], &[long]));
    let label = &root.children[2].children[1].label;
    assert!(!label.contains('\u{1b}'));
    assert!(label.chars().count() <= 48);
}

#[test]
fn each_fixed_entry_asks_for_what_it_says() {
    let none = Pins::None;
    assert_eq!(request_of(STOP, &none), Some(Request::Stop));
    assert_eq!(request_of(PAUSE, &none), Some(Request::Pause));
    let screen = |sound| Request::Screen {
        sound,
        output: None,
    };
    assert_eq!(request_of(SCREEN, &none), Some(screen(false)));
    assert_eq!(request_of(SCREEN_SOUND, &none), Some(screen(true)));
    assert_eq!(
        request_of(AREA, &none),
        Some(Request::Area { sound: false })
    );
    assert_eq!(
        request_of(AREA_SOUND, &none),
        Some(Request::Area { sound: true })
    );
    let window = |sound| Request::Window { sound, id: None };
    assert_eq!(request_of(WINDOW, &none), Some(window(false)));
    assert_eq!(request_of(WINDOW_SOUND, &none), Some(window(true)));
}

#[test]
fn a_named_entry_asks_for_what_was_pinned_when_the_menu_was_built_with_or_without_sound() {
    let all = targets(&["DP-1", "HDMI-A-1"], &[window("w1", "Terminal")]);
    let pins = pins_of(&all);
    assert_eq!(
        request_of(301, &pins),
        Some(Request::Screen {
            sound: false,
            output: Some("HDMI-A-1".into())
        })
    );
    assert_eq!(
        request_of(1302, &pins),
        Some(Request::Window {
            sound: true,
            id: Some("w1".into())
        })
    );
}

#[test]
fn what_is_not_an_entry_or_names_nothing_that_was_pinned_asks_for_nothing() {
    let pins = pins_of(&targets(&["DP-1"], &[]));
    for id in [
        0,
        -1,
        3,
        9,
        16,
        100,
        299,
        301,
        1301,
        5000,
        i32::MAX,
        i32::MIN,
    ] {
        assert_eq!(request_of(id, &pins), None, "{id}");
    }
    assert_eq!(request_of(300, &Pins::None), None, "no pins at all");
    assert_eq!(
        request_of(300, &Pins::Devices(vec![])),
        None,
        "pins of another kind"
    );
}

#[test]
fn a_pin_that_is_not_a_name_the_compositor_would_take_is_never_asked() {
    for bad in [
        "screen:",
        "screen:a b",
        "window:",
        "window:a b",
        "mouse:x",
        "x",
        "screen:é",
    ] {
        let pins = Pins::Names(vec![bad.to_owned()]);
        assert_eq!(request_of(300, &pins), None, "{bad:?}");
    }
}
