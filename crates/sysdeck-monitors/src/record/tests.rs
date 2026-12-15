use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::testing::TempDir;

fn folders(home: &TempDir) -> Folders {
    Folders {
        config: home.path().join("config"),
        session: home.path().join("session"),
    }
}

fn name(output: &str) -> Option<String> {
    Some(output.to_owned())
}

/// One of each thing that can be asked.
fn all() -> Vec<Request> {
    let mut all = Vec::new();
    for sound in [false, true] {
        all.push(Request::Screen {
            sound,
            output: None,
        });
        all.push(Request::Screen {
            sound,
            output: name("HDMI-A-1"),
        });
        all.push(Request::Area { sound });
        all.push(Request::Window { sound, id: None });
        all.push(Request::Window {
            sound,
            id: name("a1b2:c3-d4"),
        });
    }
    all.extend([Request::Stop, Request::Pause]);
    all
}

#[test]
fn each_request_is_read_back_as_it_was_asked_and_is_for_the_user_alone() {
    let home = TempDir::new();
    let folders = folders(&home);
    assert_eq!(asked(&folders), None);
    for request in all() {
        ask(&folders, &request).unwrap();
        assert_eq!(asked(&folders), Some(request));
    }
    let mode = fs::metadata(folders.record_request())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_request_is_done_once_and_the_last_one_written_stands() {
    let home = TempDir::new();
    let folders = folders(&home);
    ask(&folders, &Request::Pause).unwrap();
    ask(&folders, &Request::Stop).unwrap();
    assert_eq!(asked(&folders), Some(Request::Stop));
    clear_request(&folders).unwrap();
    assert_eq!(asked(&folders), None);
    // Nothing asked is not an error.
    clear_request(&folders).unwrap();
}

#[test]
fn only_the_words_of_the_list_are_requests() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    for text in [
        "",
        "Screen",
        "screen  sound",
        "screen sound now",
        "screen;rm",
        " stop",
        "window 12",
        "record",
        "\u{0}",
        "stop sound",
        "stop @x",
        "pause sound",
        "area @DP-1",
        "sound",
        "screen sound @DP-1",
        "screen @",
        "screen @DP-1 @DP-2",
        "screen @a b",
        "screen @../../x",
        "screen @DP-1\u{0}",
        "window @",
        "window @has space",
        "window @tab\there",
        "window @é",
        &"stop".repeat(40),
    ] {
        fs::write(folders.record_request(), text).unwrap();
        assert_eq!(asked(&folders), None, "{text:?}");
    }
}

#[test]
fn a_target_is_a_name_or_an_identifier_that_fits_and_not_one_that_is_too_long() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    let fits = "x".repeat(LONGEST_TARGET);
    let too_long = "x".repeat(LONGEST_TARGET + 1);
    fs::write(folders.record_request(), format!("screen @{fits}")).unwrap();
    assert!(asked(&folders).is_some());
    fs::write(folders.record_request(), format!("screen @{too_long}")).unwrap();
    assert_eq!(asked(&folders), None);
    fs::write(folders.record_request(), format!("window @{too_long}")).unwrap();
    assert_eq!(asked(&folders), None);
}

#[test]
fn a_window_identifier_may_have_more_characters_than_a_screen_name() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    fs::write(folders.record_request(), "window @9f/a=b+c~d").unwrap();
    assert!(asked(&folders).is_some());
    fs::write(folders.record_request(), "screen @9f/a=b").unwrap();
    assert_eq!(asked(&folders), None);
}

#[test]
fn a_line_break_after_the_words_is_allowed() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    fs::write(folders.record_request(), "area sound\n").unwrap();
    assert_eq!(asked(&folders), Some(Request::Area { sound: true }));
}

#[test]
fn a_recording_says_since_when_and_none_takes_it_away() {
    let home = TempDir::new();
    let folders = folders(&home);
    assert_eq!(active_since(&folders), None);
    set_active(&folders, Some(1_700_000_000)).unwrap();
    assert_eq!(active_since(&folders), Some(1_700_000_000));
    set_active(&folders, None).unwrap();
    assert_eq!(active_since(&folders), None);
    assert!(!folders.recording().exists());
    set_active(&folders, None).unwrap();
}

#[test]
fn what_is_not_a_time_says_nothing_is_recording() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    for text in ["yes", "-1", "", "99999999999999999999999"] {
        fs::write(folders.recording(), text).unwrap();
        assert_eq!(active_since(&folders), None, "{text:?}");
    }
}
