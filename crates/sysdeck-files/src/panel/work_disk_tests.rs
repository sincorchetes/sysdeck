//! The keys over a real disk, in a folder of their own: what the user would see happen.

use std::{fs, sync::Arc};

use super::{
    tests::{names, press, pump, typed, under},
    *,
};
use crate::{fs::Disk, ops::Places, scratch::Scratch};

fn ch(c: char) -> KeyCode {
    KeyCode::Char(c)
}

/// A panel in `home/work` of a scratch folder, whose trash is inside it too.
fn work(scratch: &Scratch) -> (FilesPanel, Arc<Disk>) {
    let places = Places::new(scratch.path("home"), scratch.path("home/.trash"));
    let disk = Arc::new(Disk::in_places(places));
    let folder = scratch.path("home/work");
    let mut panel = FilesPanel::on(disk.clone(), folder.clone());
    panel.enter(folder);
    pump(&mut panel, &disk);
    (panel, disk)
}

#[test]
fn a_new_file_appears_with_the_cursor_on_it() {
    let scratch = Scratch::new();
    scratch.file("home/work/a.txt", "a");
    let (mut panel, disk) = work(&scratch);
    press(&mut panel, &disk, &[ch('a')]);
    typed(&mut panel, &disk, "b.txt");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(scratch.path("home/work/b.txt").is_file());
    assert_eq!(under(&panel), "b.txt");
    assert_eq!(panel.work.info.as_deref(), Some("Made"));
}

#[test]
fn a_new_folder_is_made_when_the_name_ends_with_a_slash() {
    let scratch = Scratch::new();
    scratch.file("home/work/a.txt", "a");
    let (mut panel, disk) = work(&scratch);
    press(&mut panel, &disk, &[ch('a')]);
    typed(&mut panel, &disk, "sub/");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(scratch.path("home/work/sub").is_dir());
    assert_eq!(under(&panel), "sub");
}

#[test]
fn rename_changes_the_name_on_the_disk_and_follows_it() {
    let scratch = Scratch::new();
    scratch.file("home/work/old.txt", "x");
    let (mut panel, disk) = work(&scratch);
    press(&mut panel, &disk, &[ch('R'), KeyCode::Home]);
    press(&mut panel, &disk, &[KeyCode::Backspace; 7]);
    typed(&mut panel, &disk, "new.txt");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(scratch.path("home/work/new.txt").exists());
    assert!(!scratch.path("home/work/old.txt").exists());
    assert_eq!(under(&panel), "new.txt");
}

#[test]
fn copy_and_paste_into_a_folder_leaves_the_original_and_never_overwrites() {
    let scratch = Scratch::new();
    scratch.file("home/work/f.txt", "original");
    fs::create_dir_all(scratch.path("home/work/dest")).unwrap();
    let (mut panel, disk) = work(&scratch);
    press(
        &mut panel,
        &disk,
        &[KeyCode::Down, ch('y'), KeyCode::Up, KeyCode::Enter],
    );
    assert_eq!(panel.folder, scratch.path("home/work/dest"));
    press(&mut panel, &disk, &[ch('p'), ch('p')]);
    assert_eq!(names(&panel), ["f (2).txt", "f.txt"]);
    assert!(scratch.path("home/work/f.txt").exists());
    assert_eq!(panel.work.info.as_deref(), Some("1 copied"));
}

#[test]
fn cut_and_paste_moves_it() {
    let scratch = Scratch::new();
    scratch.file("home/work/f.txt", "moved");
    fs::create_dir_all(scratch.path("home/work/dest")).unwrap();
    let (mut panel, disk) = work(&scratch);
    press(
        &mut panel,
        &disk,
        &[KeyCode::Down, ch('x'), KeyCode::Up, KeyCode::Enter, ch('p')],
    );
    assert!(!scratch.path("home/work/f.txt").exists());
    assert_eq!(
        fs::read_to_string(scratch.path("home/work/dest/f.txt")).unwrap(),
        "moved"
    );
}

#[test]
fn the_trash_takes_the_file_after_the_yes_and_keeps_its_record() {
    let scratch = Scratch::new();
    scratch.file("home/work/gone.txt", "bye");
    let (mut panel, disk) = work(&scratch);
    press(&mut panel, &disk, &[ch('d'), ch('y')]);
    assert!(!scratch.path("home/work/gone.txt").exists());
    assert!(scratch.path("home/.trash/files/gone.txt").exists());
    assert!(scratch.path("home/.trash/info/gone.txt.trashinfo").exists());
    assert!(names(&panel).is_empty());
}

#[test]
fn deleting_for_good_removes_a_folder_with_what_is_in_it_only_after_the_word() {
    let scratch = Scratch::new();
    scratch.file("home/work/tree/inner/deep", "x");
    let (mut panel, disk) = work(&scratch);
    press(&mut panel, &disk, &[ch('D')]);
    typed(&mut panel, &disk, "yes");
    press(&mut panel, &disk, &[KeyCode::Esc]);
    assert!(scratch.path("home/work/tree").exists(), "Esc gives up");
    press(&mut panel, &disk, &[ch('D')]);
    typed(&mut panel, &disk, "yes");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(!scratch.path("home/work/tree").exists());
}

#[test]
fn the_home_folder_cannot_be_sent_to_the_trash_from_the_folder_that_holds_it() {
    let scratch = Scratch::new();
    scratch.file("home/work/f", "x");
    let places = Places::new(scratch.path("home"), scratch.path("home/.trash"));
    let disk = Arc::new(Disk::in_places(places));
    let mut panel = FilesPanel::on(disk.clone(), scratch.root().to_path_buf());
    panel.enter(scratch.root().to_path_buf());
    pump(&mut panel, &disk);
    press(&mut panel, &disk, &[ch('d'), ch('y')]);
    assert!(scratch.path("home/work/f").exists());
    assert!(panel.notice.as_deref().unwrap().contains("home folder"));
}
