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

fn written(folders: &Folders, text: &str) {
    fs::create_dir_all(&folders.session).unwrap();
    fs::write(folders.focus_request(), text).unwrap();
}

#[test]
fn what_is_asked_is_what_is_read_and_it_is_private() {
    let home = TempDir::new();
    let folders = folders(&home);
    assert_eq!(asked(&folders), None);
    ask(&folders, "a1b2:c3-d4").unwrap();
    assert_eq!(asked(&folders).as_deref(), Some("a1b2:c3-d4"));
    let mode = fs::metadata(folders.focus_request())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    clear(&folders).unwrap();
    assert_eq!(asked(&folders), None);
    // Forgetting what is not there is not a failure.
    clear(&folders).unwrap();
}

#[test]
fn the_last_request_stands() {
    let home = TempDir::new();
    let folders = folders(&home);
    ask(&folders, "one").unwrap();
    ask(&folders, "two").unwrap();
    assert_eq!(asked(&folders).as_deref(), Some("two"));
}

#[test]
fn an_identifier_a_request_cannot_carry_is_not_asked() {
    let home = TempDir::new();
    let folders = folders(&home);
    for id in ["", "has space", "tab\there", "line\nbreak", &"x".repeat(65)] {
        assert!(ask(&folders, id).is_err(), "{id:?}");
    }
    assert!(!folders.focus_request().exists());
    ask(&folders, &"x".repeat(64)).unwrap();
}

#[test]
fn anything_but_the_exact_words_is_nothing() {
    let home = TempDir::new();
    let folders = folders(&home);
    let others = [
        "",
        "window",
        "window ",
        "window  a1",
        "window a1 b2",
        "window a1\nwindow b2",
        "window\ta1",
        "Window a1",
        "windows a1",
        "focus a1",
        "stop",
        " window a1",
        "window a1 sound",
        "window a\u{1b}[2J",
        "window \u{e9}",
    ];
    for text in others {
        written(&folders, text);
        assert_eq!(asked(&folders), None, "{text:?}");
    }
    written(&folders, "window a1\n");
    assert_eq!(asked(&folders).as_deref(), Some("a1"));
}

#[test]
fn a_request_that_is_too_long_is_nothing() {
    let home = TempDir::new();
    let folders = folders(&home);
    written(&folders, &format!("window {}", "x".repeat(65)));
    assert_eq!(asked(&folders), None);
    written(&folders, &format!("window {}\n", "x".repeat(64)));
    assert_eq!(asked(&folders), Some("x".repeat(64)));
    written(&folders, &"window a1 ".repeat(1000));
    assert_eq!(asked(&folders), None);
}
