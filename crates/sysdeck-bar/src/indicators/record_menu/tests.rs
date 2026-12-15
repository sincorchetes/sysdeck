use super::*;

fn ids(root: &Entry) -> Vec<i32> {
    root.children.iter().map(|e| e.id).collect()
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
fn with_nothing_going_on_it_asks_what_to_record_before_doing_anything() {
    let root = build(None, false);
    assert_eq!(ids(&root), [10, 11, 12, 0, 13, 14, 15]);
    assert!(!ids(&root).contains(&STOP));
}

#[test]
fn while_recording_it_only_offers_to_stop_with_the_time_and_to_pause() {
    let root = build(Some((1_000, 1_125)), false);
    assert_eq!(ids(&root), [STOP, PAUSE]);
    assert!(
        root.children[0].label.ends_with("2:05"),
        "{}",
        root.children[0].label
    );
    let resumed = build(Some((1_000, 1_125)), true);
    assert_ne!(root.children[1].label, resumed.children[1].label);
}

#[test]
fn a_clock_that_went_back_shows_no_time_and_not_a_panic() {
    let root = build(Some((2_000, 1_000)), false);
    assert!(root.children[0].label.ends_with("0:00"));
}

#[test]
fn each_entry_asks_for_what_it_says() {
    assert_eq!(request_of(STOP), Some(Request::Stop));
    assert_eq!(request_of(PAUSE), Some(Request::Pause));
    assert_eq!(request_of(SCREEN), Some(Request::Screen { sound: false }));
    assert_eq!(request_of(AREA), Some(Request::Area { sound: false }));
    assert_eq!(request_of(WINDOW), Some(Request::Window { sound: false }));
    assert_eq!(
        request_of(SCREEN_SOUND),
        Some(Request::Screen { sound: true })
    );
    assert_eq!(request_of(AREA_SOUND), Some(Request::Area { sound: true }));
    assert_eq!(
        request_of(WINDOW_SOUND),
        Some(Request::Window { sound: true })
    );
}

#[test]
fn what_is_not_an_entry_asks_for_nothing() {
    for id in [0, -1, 3, 9, 16, 100, i32::MAX, i32::MIN] {
        assert_eq!(request_of(id), None, "{id}");
    }
}
