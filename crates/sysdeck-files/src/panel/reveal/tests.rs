use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use super::*;
use crate::panel::tests::{home, press, pump, typed, under};
use crossterm::event::KeyCode;

fn reveal(panel: &mut FilesPanel, path: &str) -> bool {
    PanelView::reveal(panel, Path::new(path)).is_some()
}

#[test]
fn a_file_is_shown_in_its_folder_with_the_cursor_on_it() {
    let (mut panel, disk) = home();
    assert!(reveal(&mut panel, "/home/ana/docs/deep.txt"));
    pump(&mut panel, &*disk);
    assert_eq!(panel.folder, PathBuf::from("/home/ana/docs"));
    assert_eq!(under(&panel), "deep.txt");
}

#[test]
fn a_folder_is_selected_in_the_one_above_and_not_entered() {
    let (mut panel, disk) = home();
    assert!(reveal(&mut panel, "/home/ana/docs"));
    pump(&mut panel, &*disk);
    assert_eq!(panel.folder, PathBuf::from("/home/ana"));
    assert_eq!(under(&panel), "docs");
}

#[test]
fn a_link_is_shown_where_it_is_and_not_followed() {
    let (mut panel, disk) = home();
    assert!(reveal(&mut panel, "/etc/hosts"));
    pump(&mut panel, &*disk);
    assert!(reveal(&mut panel, "/home/shortcut"));
    pump(&mut panel, &*disk);
    assert_eq!(panel.folder, PathBuf::from("/home"));
    assert_eq!(under(&panel), "shortcut");
}

#[test]
fn a_hidden_file_shows_the_hidden_ones_and_says_so() {
    let (mut panel, disk) = home();
    assert!(!panel.show_hidden);
    assert!(reveal(&mut panel, "/home/.bashrc"));
    pump(&mut panel, &*disk);
    assert!(panel.show_hidden);
    assert!(panel.notice.is_some());
    assert_eq!(under(&panel), ".bashrc");
}

#[test]
fn a_file_that_is_not_hidden_changes_neither_the_setting_nor_the_notice() {
    let (mut panel, disk) = home();
    assert!(reveal(&mut panel, "/home/ana/a.txt"));
    pump(&mut panel, &*disk);
    assert!(!panel.show_hidden);
    assert_eq!(panel.notice, None);
}

#[test]
fn a_filter_that_would_hide_it_is_cleared() {
    let (mut panel, disk) = home();
    typed(&mut panel, &*disk, "/zzz");
    press(&mut panel, &*disk, &[KeyCode::Enter]);
    assert!(!panel.filter.is_empty());
    assert!(!panel.captures_text());
    assert!(reveal(&mut panel, "/home/ana/a.txt"));
    pump(&mut panel, &*disk);
    assert_eq!(panel.filter, "");
    assert_eq!(under(&panel), "a.txt");
}

#[test]
fn a_path_that_is_not_plain_and_absolute_is_refused_and_nothing_moves() {
    let (mut panel, _disk) = home();
    for path in [
        "ana/a.txt",
        "/home/../etc/hosts",
        "/home/./ana",
        "/home/ana/..",
        "/home//ana",
        "/home/ana/",
        "/",
        "",
    ] {
        assert!(!reveal(&mut panel, path), "{path:?}");
    }
    let not_text = Path::new(OsStr::from_bytes(b"/home/\xff"));
    assert!(PanelView::reveal(&mut panel, not_text).is_none());
    assert_eq!(panel.folder, PathBuf::from("/home"));
    assert!(!panel.show_hidden);
}

#[test]
fn while_a_line_is_being_typed_it_is_refused() {
    let (mut panel, disk) = home();
    typed(&mut panel, &*disk, "g");
    assert!(panel.captures_text());
    assert!(!reveal(&mut panel, "/etc/hosts"));
    assert_eq!(panel.folder, PathBuf::from("/home"));
}

#[test]
fn a_panel_that_was_never_shown_goes_there_when_it_is_first_shown() {
    let (_, disk) = home();
    let mut panel = FilesPanel::on(disk, "/etc".into());
    assert!(reveal(&mut panel, "/home/ana/b.md"));
    assert_eq!(panel.folder, PathBuf::from("/home/ana"));
    panel.on_open();
    assert_eq!(panel.folder, PathBuf::from("/home/ana"));
    assert_eq!(panel.selected.as_deref(), Some("b.md"));
}
