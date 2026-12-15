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

fn window(id: &str, title: &str) -> Window {
    Window::new(id, title)
}

fn program(id: &str, app_id: &str, title: &str) -> Window {
    Window {
        app_id: app_id.to_owned(),
        ..Window::new(id, title)
    }
}

#[test]
fn the_program_of_a_window_is_the_second_column_and_comes_back() {
    let home = TempDir::new();
    let folders = folders(&home);
    let listed = [
        program("a1", "org.mozilla.firefox", "Home"),
        window("b2", "x"),
    ];
    tell_windows(&folders, &listed).unwrap();
    let text = fs::read_to_string(folders.windows()).unwrap();
    assert_eq!(text, "a1\torg.mozilla.firefox\tHome\nb2\t\tx\n");
    assert_eq!(windows(&folders), listed);
}

#[test]
fn a_line_of_the_old_format_is_read_with_no_program() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    fs::write(folders.windows(), "a1\tTerminal\nb2\tapp\tMail\n").unwrap();
    assert_eq!(
        windows(&folders),
        [window("a1", "Terminal"), program("b2", "app", "Mail")]
    );
}

#[test]
fn a_program_that_is_not_a_name_is_none_and_one_that_is_long_is_none() {
    let home = TempDir::new();
    let folders = folders(&home);
    let long = "a".repeat(65);
    let listed = [
        program("a1", "has space", "t"),
        program("b2", "x\ty\u{1b}[2J", "t"),
        program("c3", &long, "t"),
        program("d4", &"a".repeat(64), "t"),
        program("e5", "\u{e9}", "t"),
    ];
    tell_windows(&folders, &listed).unwrap();
    let read = windows(&folders);
    let apps: Vec<_> = read.iter().map(|w| w.app_id.as_str()).collect();
    assert_eq!(apps, ["", "", "", "a".repeat(64).as_str(), ""]);
    // Whatever a file says is cleaned again on the way in.
    fs::write(folders.windows(), format!("a1\t{long}\tt\nb2\ta b\tt\n")).unwrap();
    assert!(windows(&folders).iter().all(|w| w.app_id.is_empty()));
}

#[test]
fn a_full_list_of_the_longest_lines_still_fits_in_what_is_read() {
    let home = TempDir::new();
    let folders = folders(&home);
    let longest = program(&"i".repeat(64), &"a".repeat(64), &"é".repeat(200));
    tell_windows(&folders, &vec![longest; 40]).unwrap();
    assert_eq!(windows(&folders).len(), MOST_WINDOWS);
}

#[test]
fn the_windows_are_read_back_in_order_and_the_file_is_for_the_user_alone() {
    let home = TempDir::new();
    let folders = folders(&home);
    assert_eq!(windows(&folders), []);
    let listed = [window("a1", "Terminal"), window("b2", "Mail — inbox")];
    assert!(tell_windows(&folders, &listed).unwrap());
    assert_eq!(windows(&folders), listed);
    let mode = fs::metadata(folders.windows())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_list_that_says_the_same_is_not_written_again() {
    let home = TempDir::new();
    let folders = folders(&home);
    let listed = [window("a1", "Terminal")];
    assert!(tell_windows(&folders, &listed).unwrap());
    assert!(!tell_windows(&folders, &listed).unwrap());
    assert!(tell_windows(&folders, &[window("a1", "Other")]).unwrap());
    assert!(tell_windows(&folders, &[]).unwrap());
    assert_eq!(windows(&folders), []);
}

#[test]
fn what_a_program_calls_its_window_cannot_make_another_line_or_another_window() {
    let home = TempDir::new();
    let folders = folders(&home);
    let hostile = window("a1", "one\ttwo\nb2\tinjected\u{1b}[2J\u{7}");
    tell_windows(&folders, &[hostile]).unwrap();
    let read = windows(&folders);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].id, "a1");
    assert_eq!(read[0].title, "onetwob2injected[2J");
}

#[test]
fn a_title_is_cut_and_at_most_so_many_windows_are_listed() {
    let home = TempDir::new();
    let folders = folders(&home);
    let many: Vec<_> = (0..50)
        .map(|n| window(&format!("w{n}"), &"é".repeat(200)))
        .collect();
    tell_windows(&folders, &many).unwrap();
    let read = windows(&folders);
    assert_eq!(read.len(), MOST_WINDOWS);
    assert!(read.iter().all(|w| w.title.chars().count() == 80));
}

#[test]
fn a_window_whose_identifier_a_request_could_not_name_is_not_listed() {
    let home = TempDir::new();
    let folders = folders(&home);
    let listed = [
        window("", "none"),
        window("has space", "space"),
        window(&"x".repeat(65), "long"),
        window("tab\there", "tab"),
        window("ok", "fine"),
    ];
    tell_windows(&folders, &listed).unwrap();
    assert_eq!(windows(&folders), [window("ok", "fine")]);
}

#[test]
fn lines_that_make_no_sense_are_left_out_of_what_is_read() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    fs::write(
        folders.windows(),
        "no tab here\n\ttitle with no id\nfine\tTitle\nbad id\tx\n",
    )
    .unwrap();
    assert_eq!(windows(&folders), [window("fine", "Title")]);
}

#[test]
fn a_file_that_is_too_long_says_nothing() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    fs::write(folders.windows(), "a\tb\n".repeat(10_000)).unwrap();
    assert_eq!(windows(&folders), []);
}
