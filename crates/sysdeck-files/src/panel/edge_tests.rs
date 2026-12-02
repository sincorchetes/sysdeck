//! Failures, answers that arrive late and the limits of the panel.

use std::{io, sync::Arc};

use super::{
    tests::{disk, home, names, panel_on, press},
    *,
};
use crate::fake::file;

#[test]
fn a_folder_that_cannot_be_read_says_why_and_the_way_back_still_works() {
    let disk = Arc::new(disk().failing("/home/bob", io::ErrorKind::PermissionDenied));
    let mut panel = panel_on(&disk, "/home");
    press(&mut panel, &disk, &[KeyCode::Down, KeyCode::Enter]);
    assert!(matches!(panel.entries, Load::Failed(_)));
    assert!(panel.visible().is_empty() && panel.current().is_none());
    press(&mut panel, &disk, &[KeyCode::Backspace]);
    assert_eq!(panel.folder, PathBuf::from("/home"));
    assert!(matches!(panel.entries, Load::Ready(_)));
}

#[test]
fn a_file_that_cannot_be_read_says_why_in_the_preview() {
    let disk = Arc::new(disk().failing("/home/notes.txt", io::ErrorKind::PermissionDenied));
    let mut panel = panel_on(&disk, "/home");
    press(&mut panel, &disk, &[KeyCode::End]);
    assert!(panel.preview_error.is_some());
    press(&mut panel, &disk, &[KeyCode::Home]);
    assert!(panel.preview_error.is_none(), "the next one starts clean");
}

#[test]
fn an_empty_folder_has_nothing_to_select_or_preview() {
    let disk = Arc::new(disk());
    let mut panel = panel_on(&disk, "/home/bob");
    assert!(panel.current().is_none());
    assert_eq!(panel.preview, Preview::Nothing);
    press(
        &mut panel,
        &disk,
        &[KeyCode::Char('j'), KeyCode::End, KeyCode::Enter],
    );
    assert_eq!(panel.folder, PathBuf::from("/home/bob"));
}

#[test]
fn answers_that_are_no_longer_wanted_are_dropped() {
    let (mut panel, _) = home();
    let stale = crate::model::Listing {
        entries: vec![file("old", 1)],
        truncated: false,
    };
    panel.apply(Box::new(Message::Listed {
        id: u64::MAX,
        role: crate::job::Role::Current,
        result: Ok(stale),
    }));
    assert!(!names(&panel).contains(&"old".to_owned()));
    panel.apply(Box::new(Message::Previewed {
        id: u64::MAX,
        result: Ok(Preview::Special),
    }));
    assert_ne!(panel.preview, Preview::Special);
}

#[test]
fn messages_that_are_not_ours_are_ignored_and_keys_need_the_work_area() {
    let (mut panel, _) = home();
    panel.apply(Box::new("not a message"));
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn a_full_queue_says_so_instead_of_waiting() {
    let (mut panel, _) = home();
    for _ in 0..QUEUED_COMMANDS * 2 {
        let _ = panel.handle_key(KeyCode::Char('j'), Focus::Work);
        let _ = panel.handle_key(KeyCode::Char('k'), Focus::Work);
    }
    assert!(panel.notice.is_some() || panel.handle_key(KeyCode::Char('j'), Focus::Work).is_empty());
}

#[test]
fn the_disk_is_only_read_once_the_panel_is_shown_and_the_job_starts_once() {
    let disk = Arc::new(disk());
    let mut panel = FilesPanel::on(disk.clone(), "/home".into());
    assert!(disk.log().is_empty());
    assert!(matches!(panel.entries, Load::Idle));
    assert_eq!(panel.on_open().len(), 1);
    assert!(matches!(panel.entries, Load::Loading));
    assert!(panel.on_open().is_empty());
}

#[test]
fn the_help_lists_every_key() {
    let (panel, _) = home();
    let keys: Vec<String> = panel
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter())
        .map(|s| s.keys.clone())
        .collect();
    for wanted in [
        "j/k",
        "PgUp/PgDn",
        "Home/End",
        "Backspace/-",
        "g",
        "~",
        "/",
        "f",
        ".",
        "s",
        "r",
    ] {
        assert!(keys.iter().any(|k| k == wanted), "{wanted}");
    }
}
