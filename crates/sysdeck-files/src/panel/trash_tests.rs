//! The trash: opening it, what it says about each thing, putting back and emptying.

use std::{fs, sync::Arc};

use super::{
    tests::{names, panel_on, press, typed, under},
    *,
};
use crate::{
    fake::{MemoryFs, file},
    fs::Disk,
    ops::Places,
    scratch::Scratch,
};

fn ch(c: char) -> KeyCode {
    KeyCode::Char(c)
}

fn with_trash() -> (FilesPanel, Arc<MemoryFs>) {
    let disk = Arc::new(
        MemoryFs::default()
            .trash("/t/files")
            .folder("/home", vec![file("a", 1)])
            .folder("/t/files", vec![file("old.txt", 5), file("older.txt", 6)]),
    );
    (panel_on(&disk, "/home"), disk)
}

fn asked(disk: &MemoryFs) -> Vec<String> {
    disk.log()
        .into_iter()
        .filter(|l| l.starts_with("operate"))
        .collect()
}

#[test]
fn t_opens_the_trash_and_the_header_says_so() {
    let (mut panel, disk) = with_trash();
    assert!(!panel.in_trash());
    press(&mut panel, &disk, &[ch('T')]);
    assert!(panel.in_trash());
    assert_eq!(names(&panel), ["old.txt", "older.txt"]);
}

#[test]
fn a_disk_without_a_trash_says_so() {
    let disk = Arc::new(MemoryFs::default().folder("/home", vec![file("a", 1)]));
    let mut panel = panel_on(&disk, "/home");
    press(&mut panel, &disk, &[ch('T')]);
    assert!(!panel.in_trash());
    assert_eq!(panel.notice.as_deref(), Some("This disk has no trash"));
}

#[test]
fn u_puts_back_what_is_marked_or_under_the_cursor() {
    let (mut panel, disk) = with_trash();
    press(&mut panel, &disk, &[ch('T'), ch('U')]);
    let log = asked(&disk);
    assert!(
        log[0].contains("Restore") && log[0].contains("old.txt"),
        "{log:?}"
    );
    press(&mut panel, &disk, &[ch('*'), ch('U')]);
    assert!(asked(&disk)[1].contains("older.txt"));
    assert_eq!(panel.work.info.as_deref(), Some("1 put back"));
}

#[test]
fn u_and_e_are_for_the_trash_only() {
    let (mut panel, disk) = with_trash();
    press(&mut panel, &disk, &[ch('U')]);
    assert!(panel.notice.as_deref().unwrap().contains("press T"));
    press(&mut panel, &disk, &[ch('E')]);
    assert!(panel.typing.is_none() && asked(&disk).is_empty());
}

#[test]
fn what_would_put_things_in_the_trash_by_hand_or_take_them_out_without_their_record_is_refused() {
    let (mut panel, disk) = with_trash();
    press(&mut panel, &disk, &[ch('y'), ch('T')]);
    for key in ['x', 'p', 'a', 'R', 'd'] {
        press(&mut panel, &disk, &[ch(key)]);
        assert!(
            panel.typing.is_none() && panel.work.confirm.is_none(),
            "{key}"
        );
        assert!(
            panel
                .notice
                .as_deref()
                .unwrap()
                .contains("Not in the trash"),
            "{key}"
        );
    }
    assert!(asked(&disk).is_empty());
}

#[test]
fn deleting_for_good_works_in_the_trash_and_emptying_needs_the_word() {
    let (mut panel, disk) = with_trash();
    press(&mut panel, &disk, &[ch('T'), ch('D')]);
    typed(&mut panel, &disk, "yes");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(asked(&disk)[0].contains("Remove"));
    press(&mut panel, &disk, &[ch('E')]);
    typed(&mut panel, &disk, "no");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert_eq!(asked(&disk).len(), 1);
    press(&mut panel, &disk, &[ch('E')]);
    typed(&mut panel, &disk, "yes");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert_eq!(asked(&disk)[1], "operate Empty");
}

/// A panel over a real disk whose home and trash are in `scratch`.
fn real(scratch: &Scratch) -> (FilesPanel, Arc<Disk>) {
    let places = Places::new(scratch.path("home"), scratch.path("home/.trash"));
    let disk = Arc::new(Disk::in_places(places));
    let folder = scratch.path("home/work");
    let mut panel = FilesPanel::on(disk.clone(), folder.clone());
    panel.enter(folder);
    super::tests::pump(&mut panel, &disk);
    (panel, disk)
}

#[test]
fn the_whole_trip_to_the_trash_and_back() {
    let scratch = Scratch::new();
    scratch.file("home/work/keep.txt", "precious");
    let (mut panel, disk) = real(&scratch);
    press(&mut panel, &disk, &[ch('d'), ch('y')]);
    assert!(!scratch.path("home/work/keep.txt").exists());
    press(&mut panel, &disk, &[ch('T')]);
    assert_eq!(under(&panel), "keep.txt");
    let origin = panel.current().unwrap().origin.clone().unwrap();
    assert!(origin.path.ends_with("/home/work/keep.txt"), "{origin:?}");
    press(&mut panel, &disk, &[ch('U')]);
    assert_eq!(
        fs::read_to_string(scratch.path("home/work/keep.txt")).unwrap(),
        "precious"
    );
    assert!(names(&panel).is_empty(), "it left the trash");
}

#[test]
fn deleting_in_the_trash_takes_the_record_and_emptying_leaves_nothing() {
    let scratch = Scratch::new();
    scratch.file("home/work/a", "1");
    scratch.file("home/work/b", "2");
    let (mut panel, disk) = real(&scratch);
    press(&mut panel, &disk, &[ch('*'), ch('d'), ch('y'), ch('T')]);
    assert_eq!(names(&panel), ["a", "b"]);
    press(&mut panel, &disk, &[ch('D')]);
    typed(&mut panel, &disk, "yes");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert_eq!(names(&panel), ["b"]);
    assert!(!scratch.path("home/.trash/info/a.trashinfo").exists());
    press(&mut panel, &disk, &[ch('E')]);
    typed(&mut panel, &disk, "yes");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(names(&panel).is_empty());
    assert_eq!(
        fs::read_dir(scratch.path("home/.trash/info"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn a_trash_that_was_never_used_is_empty_not_an_error() {
    let scratch = Scratch::new();
    scratch.file("home/work/a", "1");
    let (mut panel, disk) = real(&scratch);
    press(&mut panel, &disk, &[ch('T')]);
    assert!(panel.in_trash());
    assert!(matches!(panel.entries, Load::Ready(_)));
    assert!(names(&panel).is_empty());
}
