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

const ALL: [Request; 8] = [
    Request::Screen { sound: false },
    Request::Screen { sound: true },
    Request::Area { sound: false },
    Request::Area { sound: true },
    Request::Window { sound: false },
    Request::Window { sound: true },
    Request::Stop,
    Request::Pause,
];

#[test]
fn each_request_is_read_back_as_it_was_asked_and_is_for_the_user_alone() {
    let home = TempDir::new();
    let folders = folders(&home);
    assert_eq!(asked(&folders), None);
    for request in ALL {
        ask(&folders, request).unwrap();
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
    ask(&folders, Request::Pause).unwrap();
    ask(&folders, Request::Stop).unwrap();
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
        &"stop".repeat(20),
    ] {
        fs::write(folders.record_request(), text).unwrap();
        assert_eq!(asked(&folders), None, "{text:?}");
    }
}

#[test]
fn a_line_break_after_the_word_is_allowed() {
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
