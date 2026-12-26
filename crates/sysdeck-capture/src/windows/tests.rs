use sysdeck_wayland::testing::foreign_toplevel_list::{Script, Spec, start};

use super::*;

fn said(details: &mut Details, identifier: &str, title: &str, app_id: &str) {
    details.said_identifier(identifier.to_owned());
    details.said_title(title.to_owned());
    details.said_app_id(app_id.to_owned());
}

#[test]
fn a_window_says_its_identifier_its_title_and_the_program_that_has_it() {
    let mut details = Details::default();
    said(&mut details, "abc123", "Terminal", "foot");
    assert_eq!(
        details.window,
        Window {
            identifier: "abc123".to_owned(),
            title: "Terminal".to_owned(),
            app_id: "foot".to_owned(),
        }
    );
    assert!(!details.closed);
}

#[test]
fn a_new_title_replaces_the_old_one() {
    let mut details = Details::default();
    said(&mut details, "abc123", "old", "a");
    details.said_title("new".to_owned());
    assert_eq!(details.window.title, "new");
    assert_eq!(details.window.identifier, "abc123");
}

#[test]
fn what_a_window_says_is_cut_by_characters_and_not_by_bytes() {
    let mut details = Details::default();
    said(
        &mut details,
        &"i".repeat(500),
        &"ñ".repeat(1000),
        &"a".repeat(1000),
    );
    assert_eq!(details.window.identifier.chars().count(), MOST_IDENTIFIER);
    assert_eq!(details.window.title.chars().count(), MOST_NAME);
    assert_eq!(details.window.app_id.chars().count(), MOST_NAME);
}

#[test]
fn nothing_is_listed_until_the_compositor_says_what_a_window_is() {
    let windows: Windows<u32> = Windows::default();
    assert!(windows.open().is_empty());
    assert!(windows.handle_of("abc123").is_none());
    assert!(windows.handle_of("").is_none());
}

/// A list whose windows are numbers, each said by its own events.
fn listed(windows: &[(u32, &str, &str)]) -> Windows<u32> {
    let mut list = Windows::default();
    for (key, identifier, title) in windows {
        list.add(*key);
        list.said_identifier(key, (*identifier).to_owned());
        list.said_title(key, (*title).to_owned());
    }
    list
}

#[test]
fn a_window_is_listed_once_it_has_said_what_it_is_and_not_before() {
    let mut list: Windows<u32> = Windows::default();
    list.add(1);
    assert!(list.open().is_empty());
    list.said_title(&1, "only a title".to_owned());
    assert!(list.open().is_empty());
    list.said_identifier(&1, "abc".to_owned());
    assert_eq!(list.open().len(), 1);
    assert_eq!(list.open()[0].title, "only a title");
}

#[test]
fn a_window_says_what_it_has_of_its_program() {
    let mut list = listed(&[(1, "a", "first")]);
    list.said_app_id(&1, "foot".to_owned());
    assert_eq!(list.open()[0].app_id, "foot");
}

#[test]
fn what_a_window_says_reaches_that_window_and_no_other() {
    let mut list = listed(&[(1, "a", "first"), (2, "b", "second")]);
    list.said_title(&2, "renamed".to_owned());
    let titles: Vec<String> = list.open().into_iter().map(|w| w.title).collect();
    assert_eq!(titles, ["first", "renamed"]);
    // What is said of a window that is not there is nothing.
    list.said_closed(&9);
    list.said_title(&9, "ghost".to_owned());
    assert_eq!(list.open().len(), 2);
}

#[test]
fn a_window_that_closes_is_neither_listed_nor_found() {
    let mut list = listed(&[(1, "a", "x"), (2, "b", "y")]);
    assert_eq!(list.handle_of("a"), Some(&1));
    list.said_closed(&1);
    assert_eq!(list.handle_of("a"), None);
    assert_eq!(list.handle_of("b"), Some(&2));
    let open: Vec<String> = list.open().into_iter().map(|w| w.identifier).collect();
    assert_eq!(open, ["b"]);
}

#[test]
fn a_window_is_found_by_its_identifier_exactly() {
    let list = listed(&[(1, "abc", "x"), (2, "abd", "y")]);
    assert_eq!(list.handle_of("abc"), Some(&1));
    assert_eq!(list.handle_of("abd"), Some(&2));
    for other in ["ab", "abcd", "ABC", ""] {
        assert_eq!(list.handle_of(other), None, "{other}");
    }
}

#[test]
fn the_list_is_bounded_and_those_that_closed_make_room() {
    let mut list: Windows<usize> = Windows::default();
    for key in 0..MOST_WINDOWS {
        list.add(key);
        list.said_identifier(&key, key.to_string());
    }
    assert_eq!(list.open().len(), MOST_WINDOWS);
    // One more is not kept while all are open...
    list.add(MOST_WINDOWS);
    list.said_identifier(&MOST_WINDOWS, "late".to_owned());
    assert_eq!(list.handle_of("late"), None);
    assert_eq!(list.open().len(), MOST_WINDOWS);
    // ...and it is when one has closed.
    list.said_closed(&0);
    list.add(MOST_WINDOWS);
    list.said_identifier(&MOST_WINDOWS, "late".to_owned());
    assert_eq!(list.handle_of("late"), Some(&MOST_WINDOWS));
    assert_eq!(list.open().len(), MOST_WINDOWS);
}

/// The windows that `seen` is told of by a compositor of the test that lists these.
fn told_by_a_compositor(script: Script) -> Seen {
    use sysdeck_wayland::foreign_toplevel_list::ForeignToplevelListState;
    use sysdeck_wayland::reexports::wayland_client::Connection;
    use sysdeck_wayland::reexports::wayland_client::globals::registry_queue_init;

    let (socket, _told) = start(script);
    let connection = Connection::from_socket(socket).expect("a connection over the socket");
    let (globals, mut queue) = registry_queue_init::<Seen>(&connection).expect("the globals");
    let _list = ForeignToplevelListState::bind(&globals, &queue.handle()).expect("the list");
    let mut seen = Seen::default();
    for _ in 0..3 {
        queue.roundtrip(&mut seen).expect("the compositor answers");
    }
    seen
}

fn window(identifier: &str, title: &str, app_id: &str) -> Spec {
    Spec {
        identifier: identifier.to_owned(),
        title: title.to_owned(),
        app_id: app_id.to_owned(),
    }
}

#[test]
fn what_the_library_hands_over_reaches_the_list_of_windows() {
    let seen = told_by_a_compositor(Script {
        toplevels: vec![
            window("abc", "Terminal", "foot"),
            window("def", "Files", "files"),
        ],
        ..Script::default()
    });
    let mut open = seen.windows.open();
    open.sort_by(|a, b| a.identifier.cmp(&b.identifier));
    assert_eq!(
        open,
        [
            Window {
                identifier: "abc".to_owned(),
                title: "Terminal".to_owned(),
                app_id: "foot".to_owned(),
            },
            Window {
                identifier: "def".to_owned(),
                title: "Files".to_owned(),
                app_id: "files".to_owned(),
            },
        ]
    );
    assert!(seen.windows.handle_of("abc").is_some());
    assert!(seen.windows.handle_of("zzz").is_none());
}

#[test]
fn a_window_that_closes_leaves_the_list() {
    let seen = told_by_a_compositor(Script {
        toplevels: vec![
            window("abc", "Terminal", "foot"),
            window("def", "Files", "files"),
        ],
        then_close_first: true,
    });
    let open: Vec<String> = seen
        .windows
        .open()
        .into_iter()
        .map(|w| w.identifier)
        .collect();
    assert_eq!(open, ["def"]);
    assert!(seen.windows.handle_of("abc").is_none());
}
