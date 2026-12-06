use std::sync::Arc;

use super::*;
use crate::{
    fake::{MemoryFs, dir, file, link_to_dir},
    job::answer,
};

/// A disk with a home folder of a few things, and a panel on it.
pub(crate) fn disk() -> MemoryFs {
    MemoryFs::default()
        .folder("/", vec![dir("home"), dir("etc")])
        .folder(
            "/home",
            vec![
                dir("ana"),
                dir("bob"),
                file("notes.txt", 12),
                file(".bashrc", 3),
                link_to_dir("shortcut"),
            ],
        )
        .folder(
            "/home/ana",
            vec![file("a.txt", 5), dir("docs"), file("b.md", 50_000)],
        )
        .folder("/home/ana/docs", vec![file("deep.txt", 1)])
        .folder("/home/bob", vec![])
        .folder("/etc", vec![file("hosts", 9)])
        .text("/home/notes.txt", &["hello", "world"])
        .text("/home/ana/a.txt", &["the first file"])
        .text("/home/ana/b.md", &["# title"])
}

pub(crate) fn panel_on(disk: &Arc<MemoryFs>, folder: &str) -> FilesPanel {
    let mut panel = FilesPanel::on(disk.clone(), folder.into());
    panel.enter(folder.into());
    pump(&mut panel, disk);
    panel
}

/// Does what the panel asked of the disk, and gives it the answers, until it asks no more.
pub(crate) fn pump(panel: &mut FilesPanel, disk: &dyn Filesystem) {
    loop {
        let commands: Vec<Command> =
            std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect();
        if commands.is_empty() {
            return;
        }
        for command in commands {
            for message in respond(panel, disk, command) {
                panel.apply(Box::new(message));
            }
        }
    }
}

/// The answer of something that is ready at once, as the fake courier is.
fn ready<T>(future: futures_util::future::BoxFuture<'_, T>) -> T {
    futures_util::FutureExt::now_or_never(future).expect("the fake courier answers at once")
}

/// What the job would answer, with the courier of the panel answering at once.
fn respond(panel: &FilesPanel, disk: &dyn Filesystem, command: Command) -> Vec<Message> {
    match command {
        Command::Devices => vec![Message::Devices(ready(panel.courier.devices()))],
        Command::Open { path, choose } => {
            vec![Message::Opened(ready(panel.courier.open(path, choose)))]
        }
        Command::Email { mail, files } => {
            vec![Message::Emailed(ready(panel.courier.email(mail, files)))]
        }
        Command::Send {
            peer,
            files,
            cancel,
        } => {
            let (steps, mut seen) = tokio::sync::mpsc::channel(64);
            let result = ready(panel.courier.send(peer, files, steps, cancel));
            let mut messages: Vec<Message> = std::iter::from_fn(|| seen.try_recv().ok())
                .map(Message::Progress)
                .collect();
            messages.push(Message::Sent(result));
            messages
        }
        other => answer(disk, other).into_iter().collect(),
    }
}

pub(crate) fn press(panel: &mut FilesPanel, disk: &dyn Filesystem, keys: &[KeyCode]) {
    for key in keys {
        assert!(panel.handle_key(*key, Focus::Work).is_empty());
        pump(panel, disk);
    }
}

pub(crate) fn typed(panel: &mut FilesPanel, disk: &dyn Filesystem, text: &str) {
    for c in text.chars() {
        press(panel, disk, &[KeyCode::Char(c)]);
    }
}

pub(crate) fn names(panel: &FilesPanel) -> Vec<String> {
    panel.visible().iter().map(|e| e.name.clone()).collect()
}

pub(crate) fn under(panel: &FilesPanel) -> String {
    panel.current().map(|e| e.name.clone()).unwrap_or_default()
}

pub(crate) fn home() -> (FilesPanel, Arc<MemoryFs>) {
    let disk = Arc::new(disk());
    (panel_on(&disk, "/home"), disk)
}

#[test]
fn the_folder_is_read_sorted_with_the_folders_first_and_the_hidden_ones_left_out() {
    let (panel, _) = home();
    assert_eq!(names(&panel), ["ana", "bob", "shortcut", "notes.txt"]);
    assert_eq!(under(&panel), "ana", "the cursor starts on the first");
    assert_eq!(
        panel.above.as_ref().unwrap().entries.len(),
        2,
        "the folder above is read too"
    );
}

#[test]
fn what_is_under_the_cursor_is_previewed_a_folder_by_its_entries_and_a_file_by_its_lines() {
    let (mut panel, disk) = home();
    let Preview::Folder(listing) = &panel.preview else {
        panic!("a folder");
    };
    assert_eq!(listing.entries.len(), 3);
    press(
        &mut panel,
        &disk,
        &[KeyCode::Char('j'), KeyCode::Char('j'), KeyCode::Char('j')],
    );
    assert_eq!(under(&panel), "notes.txt");
    assert_eq!(
        panel.preview,
        Preview::Text {
            lines: vec!["hello".into(), "world".into()],
            more: false
        }
    );
}

#[test]
fn the_cursor_moves_by_one_a_page_and_to_the_ends_and_stops_at_both() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[KeyCode::Up]);
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, &disk, &[KeyCode::Down, KeyCode::Char('j')]);
    assert_eq!(under(&panel), "shortcut");
    press(&mut panel, &disk, &[KeyCode::PageDown]);
    assert_eq!(under(&panel), "notes.txt", "a page stops at the last");
    press(&mut panel, &disk, &[KeyCode::PageUp]);
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, &disk, &[KeyCode::End]);
    assert_eq!(under(&panel), "notes.txt");
    press(&mut panel, &disk, &[KeyCode::Home, KeyCode::Char('k')]);
    assert_eq!(under(&panel), "ana");
}

#[test]
fn a_preview_is_asked_for_once_for_what_stays_under_the_cursor() {
    let (mut panel, disk) = home();
    let before = disk.log().len();
    press(&mut panel, &disk, &[KeyCode::Up, KeyCode::Home]);
    assert_eq!(
        disk.log().len(),
        before,
        "it is not read again for the same entry"
    );
}

#[test]
fn enter_l_and_right_go_into_a_folder_and_into_a_link_to_one() {
    for key in [KeyCode::Enter, KeyCode::Char('l'), KeyCode::Right] {
        let (mut panel, disk) = home();
        press(&mut panel, &disk, &[key]);
        assert_eq!(panel.folder, PathBuf::from("/home/ana"), "{key:?}");
        assert_eq!(names(&panel), ["docs", "a.txt", "b.md"]);
    }
    let disk = Arc::new(disk().folder("/home/shortcut", vec![file("via-link", 1)]));
    let mut panel = panel_on(&disk, "/home");
    press(
        &mut panel,
        &disk,
        &[KeyCode::Char('j'), KeyCode::Char('j'), KeyCode::Enter],
    );
    assert_eq!(panel.folder, PathBuf::from("/home/shortcut"));
}

#[test]
fn enter_on_a_file_does_not_open_it_and_changes_nothing() {
    let (mut panel, disk) = home();
    press(
        &mut panel,
        &disk,
        &[KeyCode::End, KeyCode::Enter, KeyCode::Right],
    );
    assert_eq!(panel.folder, PathBuf::from("/home"));
    assert_eq!(under(&panel), "notes.txt");
}

#[test]
fn backspace_and_minus_go_up_with_the_cursor_on_the_folder_they_came_from() {
    for key in [KeyCode::Backspace, KeyCode::Char('-')] {
        let (mut panel, disk) = home();
        press(&mut panel, &disk, &[KeyCode::Down, KeyCode::Enter]);
        assert_eq!(panel.folder, PathBuf::from("/home/bob"));
        press(&mut panel, &disk, &[key]);
        assert_eq!(panel.folder, PathBuf::from("/home"), "{key:?}");
        assert_eq!(under(&panel), "bob");
    }
}

#[test]
fn at_the_root_there_is_nothing_above_and_it_says_so() {
    let disk = Arc::new(disk());
    let mut panel = panel_on(&disk, "/");
    assert!(panel.above.is_none());
    press(&mut panel, &disk, &[KeyCode::Backspace]);
    assert_eq!(panel.folder, PathBuf::from("/"));
    assert!(panel.notice.is_some());
    press(&mut panel, &disk, &[KeyCode::Char('j')]);
    assert!(panel.notice.is_none(), "the next key clears it");
}

#[test]
fn the_cursor_is_remembered_in_the_folders_that_were_left() {
    let (mut panel, disk) = home();
    press(
        &mut panel,
        &disk,
        &[KeyCode::Enter, KeyCode::Char('j'), KeyCode::Char('j')],
    );
    assert_eq!(under(&panel), "b.md");
    press(&mut panel, &disk, &[KeyCode::Backspace, KeyCode::Enter]);
    assert_eq!(under(&panel), "b.md", "back in ana it is where it was");
}
