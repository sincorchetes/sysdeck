use sysdeck_mpris::Song;

use super::*;

fn player() -> Player {
    Player {
        name: ":1.42".to_owned(),
        status: Status::Playing,
        song: Some(Song {
            title: "Blue".to_owned(),
            artists: "Eiffel 65".to_owned(),
        }),
        can_control: true,
        can_seek: true,
        can_raise: true,
        identity: "Spotify".to_owned(),
        desktop_entry: Some("spotify".to_owned()),
    }
}

fn window(id: &str, app_id: &str) -> Window {
    Window {
        id: id.to_owned(),
        app_id: app_id.to_owned(),
        title: "any".to_owned(),
    }
}

fn entry_of(root: &Entry, id: i32) -> &Entry {
    root.children.iter().find(|e| e.id == id).unwrap()
}

#[test]
fn the_menu_has_the_four_controls_and_is_pinned_to_the_player_by_its_name() {
    let (root, pins) = build(&player());
    for id in [PLAY_PAUSE, STOP, BACK, FORWARD, OPEN] {
        assert!(entry_of(&root, id).enabled, "{id}");
    }
    assert_eq!(pins, Pins::Names(vec![":1.42".to_owned()]));
}

#[test]
fn the_first_line_says_what_plays_and_cannot_be_chosen() {
    let (root, _) = build(&player());
    let heading = &root.children[0];
    assert_eq!(heading.label, "Blue — Eiffel 65");
    assert!(!heading.enabled);
    let mut silent = player();
    silent.song = None;
    assert_eq!(build(&silent).0.children[0].label, "Spotify");
}

#[test]
fn what_the_player_cannot_do_is_not_offered() {
    let mut weak = player();
    weak.can_control = false;
    weak.can_seek = false;
    let (root, _) = build(&weak);
    for id in [PLAY_PAUSE, STOP, BACK, FORWARD] {
        assert!(!entry_of(&root, id).enabled, "{id}");
    }
    assert!(entry_of(&root, OPEN).enabled);
}

#[test]
fn a_player_that_is_stopped_cannot_be_stopped_and_its_first_entry_plays() {
    let mut stopped = player();
    stopped.status = Status::Stopped;
    let (root, _) = build(&stopped);
    assert!(!entry_of(&root, STOP).enabled);
    let playing = build(&player()).0;
    assert_ne!(
        entry_of(&root, PLAY_PAUSE).label,
        entry_of(&playing, PLAY_PAUSE).label,
        "one says play and the other pause"
    );
}

#[test]
fn the_window_of_the_player_is_found_by_desktop_entry_or_name_without_regard_to_case() {
    let windows = [window("@1", "firefox"), window("@2", "Spotify")];
    assert_eq!(
        opening(&player(), &windows),
        Opening::Focus("@2".to_owned())
    );
    let mut named = player();
    named.desktop_entry = None;
    assert_eq!(opening(&named, &windows), Opening::Focus("@2".to_owned()));
}

#[test]
fn with_no_window_the_player_raises_itself_if_it_can_and_nothing_is_done_if_it_cannot() {
    let windows = [window("@1", "firefox")];
    assert_eq!(opening(&player(), &windows), Opening::Raise);
    let mut closed = player();
    closed.can_raise = false;
    assert_eq!(opening(&closed, &windows), Opening::Nothing);
    assert_eq!(opening(&closed, &[]), Opening::Nothing);
}

#[test]
fn a_window_that_says_no_application_never_belongs_to_a_player() {
    let mut nameless = player();
    nameless.identity = String::new();
    nameless.desktop_entry = Some(String::new());
    assert_eq!(opening(&nameless, &[window("@1", "")]), Opening::Raise);
}

#[test]
fn a_choice_with_pins_that_are_not_a_name_does_nothing() {
    assert!(!click(PLAY_PAUSE, &Pins::None));
    assert!(!click(PLAY_PAUSE, &Pins::Names(Vec::new())));
}

#[test]
fn the_ids_of_the_entries_differ() {
    let ids = [PLAY_PAUSE, STOP, BACK, FORWARD, OPEN];
    for (at, id) in ids.iter().enumerate() {
        assert!(!ids[..at].contains(id), "{id}");
        assert_ne!(*id, 0, "0 is the id of what cannot be chosen");
    }
}
