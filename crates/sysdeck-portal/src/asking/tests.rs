use sysdeck_capture::{Screen, Window};

use super::*;

fn screen(name: &str, position: (i32, i32)) -> Item {
    Item::Screen(Screen {
        name: name.to_owned(),
        position,
        size: (1920, 1080),
    })
}

fn window(identifier: &str) -> Item {
    Item::Window(Window {
        identifier: identifier.to_owned(),
        title: "title".to_owned(),
        app_id: "foot".to_owned(),
    })
}

#[test]
fn a_screen_is_followed_by_its_place_in_the_list_with_the_pointer_if_it_was_asked() {
    let item = screen("DP-1", (1920, 0));
    let (source, kind, position) = source_of(&item, 1, true);
    assert_eq!(source.target, Target::Screen(1));
    assert!(source.pointer);
    assert_eq!(kind, Kind::Screen);
    // Where it is among the others, which the program is told.
    assert_eq!(position, (1920, 0));
    assert!(!source_of(&item, 0, false).0.pointer);
}

#[test]
fn a_window_is_followed_by_its_identifier_and_has_the_pointer_if_it_was_asked() {
    let (source, kind, position) = source_of(&window("abc123"), 4, true);
    assert_eq!(source.target, Target::Window("abc123".to_owned()));
    assert!(source.pointer);
    assert!(!source_of(&window("abc123"), 4, false).0.pointer);
    assert_eq!(kind, Kind::Window);
    assert_eq!(position, (0, 0));
}

#[test]
fn the_place_in_the_list_of_a_window_is_not_used_to_find_it() {
    // Only an identifier tells a window: the place may be any.
    for place in [0, 3, 15] {
        let (source, ..) = source_of(&window("same"), place, false);
        assert_eq!(source.target, Target::Window("same".to_owned()));
    }
}

fn now() -> Snapshot {
    Snapshot {
        screens: vec![Screen {
            name: "DP-1".to_owned(),
            position: (0, 0),
            size: (1920, 1080),
        }],
        windows: vec![Window {
            identifier: "abc".to_owned(),
            title: "t".to_owned(),
            app_id: "foot".to_owned(),
        }],
    }
}

fn wanting(screens: bool, windows: bool) -> Wanted {
    Wanted {
        pointer: false,
        screens,
        windows,
        multiple: false,
        picture: false,
    }
}

#[test]
fn the_list_has_the_screens_first_then_the_windows_of_what_was_asked_for() {
    let both = items_of(now(), wanting(true, true));
    assert!(matches!(both[..], [Item::Screen(_), Item::Window(_)]));
    let screens = items_of(now(), wanting(true, false));
    assert!(matches!(screens[..], [Item::Screen(_)]));
    let windows = items_of(now(), wanting(false, true));
    assert!(matches!(windows[..], [Item::Window(_)]));
    assert!(items_of(now(), wanting(false, false)).is_empty());
}
