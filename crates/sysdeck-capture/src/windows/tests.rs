use super::*;

type Event = ext_foreign_toplevel_handle_v1::Event;

fn said(details: &mut Details, identifier: &str, title: &str, app_id: &str) {
    details.apply(Event::Identifier {
        identifier: identifier.to_owned(),
    });
    details.apply(Event::Title {
        title: title.to_owned(),
    });
    details.apply(Event::AppId {
        app_id: app_id.to_owned(),
    });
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
fn a_window_that_closes_is_closed_and_what_else_is_said_changes_nothing() {
    let mut details = Details::default();
    said(&mut details, "abc123", "t", "a");
    details.apply(Event::Done);
    assert!(!details.closed);
    assert_eq!(details.window.title, "t");
    details.apply(Event::Closed);
    assert!(details.closed);
}

#[test]
fn a_new_title_replaces_the_old_one() {
    let mut details = Details::default();
    said(&mut details, "abc123", "old", "a");
    details.apply(Event::Title {
        title: "new".to_owned(),
    });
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
        list.apply(
            key,
            Event::Identifier {
                identifier: (*identifier).to_owned(),
            },
        );
        list.apply(
            key,
            Event::Title {
                title: (*title).to_owned(),
            },
        );
    }
    list
}

#[test]
fn a_window_is_listed_once_it_has_said_what_it_is_and_not_before() {
    let mut list: Windows<u32> = Windows::default();
    list.add(1);
    assert!(list.open().is_empty());
    list.apply(
        &1,
        Event::Title {
            title: "only a title".to_owned(),
        },
    );
    assert!(list.open().is_empty());
    list.apply(
        &1,
        Event::Identifier {
            identifier: "abc".to_owned(),
        },
    );
    assert_eq!(list.open().len(), 1);
    assert_eq!(list.open()[0].title, "only a title");
}

#[test]
fn what_a_window_says_reaches_that_window_and_no_other() {
    let mut list = listed(&[(1, "a", "first"), (2, "b", "second")]);
    list.apply(
        &2,
        Event::Title {
            title: "renamed".to_owned(),
        },
    );
    let titles: Vec<String> = list.open().into_iter().map(|w| w.title).collect();
    assert_eq!(titles, ["first", "renamed"]);
    // What is said of a window that is not there is nothing.
    list.apply(&9, Event::Closed);
    assert_eq!(list.open().len(), 2);
}

#[test]
fn a_window_that_closes_is_neither_listed_nor_found() {
    let mut list = listed(&[(1, "a", "x"), (2, "b", "y")]);
    assert_eq!(list.handle_of("a"), Some(&1));
    list.apply(&1, Event::Closed);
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
        list.apply(
            &key,
            Event::Identifier {
                identifier: key.to_string(),
            },
        );
    }
    assert_eq!(list.open().len(), MOST_WINDOWS);
    // One more is not kept while all are open...
    list.add(MOST_WINDOWS);
    list.apply(
        &MOST_WINDOWS,
        Event::Identifier {
            identifier: "late".to_owned(),
        },
    );
    assert_eq!(list.handle_of("late"), None);
    assert_eq!(list.open().len(), MOST_WINDOWS);
    // ...and it is when one has closed.
    list.apply(&0, Event::Closed);
    list.add(MOST_WINDOWS);
    list.apply(
        &MOST_WINDOWS,
        Event::Identifier {
            identifier: "late".to_owned(),
        },
    );
    assert_eq!(list.handle_of("late"), Some(&MOST_WINDOWS));
    assert_eq!(list.open().len(), MOST_WINDOWS);
}
