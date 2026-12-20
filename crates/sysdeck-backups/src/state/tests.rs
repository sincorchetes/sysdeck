use super::*;

pub fn snapshot(id: &str) -> Snapshot {
    Snapshot {
        id: id.into(),
        time: 1_700_000_000,
        host: "h".into(),
        source: "/data".into(),
        paths: 1,
    }
}

pub fn entry(kind: Kind, name: &str, id: &str) -> Entry {
    Entry {
        kind,
        size: 10,
        id: id.into(),
        name: name.into(),
    }
}

fn list<T>(rows: Vec<T>) -> Listing<T> {
    Listing {
        rows,
        truncated: false,
        hidden: 0,
    }
}

/// Two snapshots read, the second one open at its top with a folder, a file and a pipe.
fn inside() -> Browser {
    let mut browser = Browser::default();
    browser.load_snapshots();
    browser.took_snapshots(Ok(list(vec![snapshot("s1"), snapshot("s2")])));
    browser.step(1);
    browser.enter();
    browser.took_tree(
        "s2",
        "/",
        Ok(list(vec![
            entry(Kind::Folder, "docs", "d1"),
            entry(Kind::File, "a b", "f1"),
            entry(Kind::Special, "pipe", ""),
        ])),
    );
    browser
}

#[test]
fn it_starts_by_reading_the_snapshots() {
    let mut browser = Browser::default();
    assert_eq!(browser.load_snapshots(), Command::Snapshots);
    assert_eq!(browser.snapshots, Load::Loading);
    assert_eq!(browser.len(), 0);
}

#[test]
fn entering_a_snapshot_asks_for_its_top_and_forgets_the_cursor() {
    let mut browser = Browser::default();
    browser.took_snapshots(Ok(list(vec![snapshot("s1"), snapshot("s2")])));
    browser.step(1);
    let command = browser.enter();
    assert_eq!(
        command,
        Some(Command::Tree {
            snapshot: "s2".into(),
            path: "/".into()
        })
    );
    assert_eq!((browser.cursor, browser.place.is_some()), (0, true));
}

#[test]
fn nothing_is_entered_before_the_list_is_there() {
    let mut browser = Browser::default();
    assert_eq!(browser.enter(), None);
    browser.load_snapshots();
    assert_eq!(browser.enter(), None);
}

#[test]
fn a_folder_is_entered_a_file_is_not_and_the_way_back_is_as_it_was() {
    let mut browser = inside();
    browser.step(1);
    assert_eq!(browser.enter(), None, "a file is not entered");
    browser.move_to(0);
    let command = browser.enter();
    assert_eq!(
        command,
        Some(Command::Tree {
            snapshot: "s2".into(),
            path: "/docs".into()
        })
    );
    browser.took_tree(
        "s2",
        "/docs",
        Ok(list(vec![entry(Kind::Folder, "in", "d2")])),
    );
    assert_eq!(
        browser.enter(),
        Some(Command::Tree {
            snapshot: "s2".into(),
            path: "/docs/in".into()
        })
    );
    browser.up();
    assert_eq!(browser.place.as_ref().unwrap().path, "/docs");
    browser.up();
    let place = browser.place.as_ref().unwrap();
    assert_eq!(place.path, "/");
    assert!(matches!(&place.tree, Load::Ready(l) if l.rows.len() == 3));
    assert_eq!(
        browser.cursor, 0,
        "the cursor is on the folder that was left"
    );
    browser.up();
    assert!(browser.place.is_none());
    assert_eq!(browser.cursor, 1, "and on the snapshot that was opened");
    browser.up();
    assert!(browser.place.is_none(), "there is nothing above the list");
}

#[test]
fn a_folder_that_arrives_late_is_not_the_one_that_is_open() {
    let mut browser = inside();
    browser.enter();
    browser.took_tree("s2", "/", Ok(list(vec![entry(Kind::File, "late", "x")])));
    browser.took_tree(
        "s1",
        "/docs",
        Ok(list(vec![entry(Kind::File, "other", "y")])),
    );
    let place = browser.place.as_ref().unwrap();
    assert_eq!(place.path, "/docs");
    assert_eq!(place.tree, Load::Loading, "neither of them was for it");
}

#[test]
fn a_failure_is_kept_for_the_view_and_the_cursor_stays_inside() {
    let mut browser = inside();
    browser.move_to(2);
    browser.took_tree("s2", "/", Err(Failure::Unavailable));
    assert_eq!(
        browser.place.as_ref().unwrap().tree,
        Load::Failed(Failure::Unavailable)
    );
    assert_eq!(browser.cursor, 0);
    browser.took_snapshots(Err(Failure::Denied));
    assert_eq!(browser.snapshots, Load::Failed(Failure::Denied));
}

#[test]
fn the_cursor_does_not_leave_the_rows() {
    let mut browser = inside();
    browser.step(100);
    assert_eq!(browser.cursor, 2);
    browser.step(-100);
    assert_eq!(browser.cursor, 0);
    browser.move_to(99);
    assert_eq!(browser.cursor, 2);
    let mut empty = Browser::default();
    empty.step(5);
    empty.move_to(5);
    assert_eq!(empty.cursor, 0);
}

#[test]
fn asking_pins_the_entry_with_its_whole_path_and_its_id() {
    let mut browser = inside();
    browser.step(1);
    browser.ask_restore();
    let pin = browser.confirm.clone().unwrap();
    assert_eq!(
        pin,
        Pin {
            snapshot: "s2".into(),
            path: "/a b".into(),
            id: "f1".into(),
            name: "a b".into()
        }
    );
    browser.answer(false);
    browser.move_to(0);
    browser.enter();
    browser.took_tree("s2", "/docs", Ok(list(vec![entry(Kind::File, "z", "f9")])));
    browser.ask_restore();
    assert_eq!(browser.confirm.unwrap().path, "/docs/z");
}

#[test]
fn what_cannot_be_restored_says_why_and_asks_nothing() {
    let mut browser = inside();
    browser.move_to(2);
    browser.ask_restore();
    assert_eq!(browser.outcome, Some(Outcome::Hint(Hint::NothingToRestore)));
    assert!(browser.confirm.is_none());
    let mut outside = Browser::default();
    outside.took_snapshots(Ok(list(vec![snapshot("s1")])));
    outside.ask_restore();
    assert_eq!(outside.outcome, Some(Outcome::Hint(Hint::OpenASnapshot)));
    let mut loading = inside();
    loading.reload();
    loading.ask_restore();
    assert!(
        loading.confirm.is_none(),
        "there is no entry while it reads"
    );
}

#[test]
fn what_was_pinned_is_what_is_sent_whatever_is_read_meanwhile() {
    let mut browser = inside();
    browser.step(1);
    browser.ask_restore();
    let pinned = browser.confirm.clone().unwrap();
    let command = browser.reload();
    assert!(matches!(command, Command::Tree { .. }));
    browser.took_tree(
        "s2",
        "/",
        Ok(list(vec![entry(Kind::File, "a b", "CHANGED")])),
    );
    browser.took_snapshots(Ok(list(vec![snapshot("s9")])));
    assert_eq!(
        browser.confirm.as_ref(),
        Some(&pinned),
        "nothing touched it"
    );
    assert_eq!(browser.answer(true), Some(Command::Restore(pinned.clone())));
    assert_eq!(browser.running, Some(pinned));
    assert!(browser.confirm.is_none());
}

#[test]
fn no_is_no_and_there_is_one_restore_at_a_time() {
    let mut browser = inside();
    browser.step(1);
    browser.ask_restore();
    assert_eq!(browser.answer(false), None);
    assert!(browser.confirm.is_none() && browser.running.is_none());
    assert_eq!(browser.answer(true), None, "there was nothing to answer");
    browser.ask_restore();
    browser.answer(true);
    browser.ask_restore();
    assert_eq!(browser.outcome, Some(Outcome::Hint(Hint::RestoreGoing)));
    assert!(browser.confirm.is_none());
}

#[test]
fn the_end_of_a_restore_says_what_came_of_it_and_frees_the_panel() {
    let mut browser = inside();
    browser.step(1);
    browser.ask_restore();
    let pin = browser.confirm.clone().unwrap();
    browser.answer(true);
    let other = Pin {
        id: "else".into(),
        ..pin.clone()
    };
    browser.restored(&other, Ok(Delivered::default()));
    assert!(
        browser.running.is_some(),
        "it was not the answer to this one"
    );
    let delivered = Delivered {
        files: 1,
        folder: "/x".into(),
        ..Delivered::default()
    };
    browser.restored(&pin, Ok(delivered.clone()));
    assert_eq!(
        browser.outcome,
        Some(Outcome::Done {
            name: "a b".into(),
            delivered
        })
    );
    assert!(browser.running.is_none());
    browser.ask_restore();
    browser.answer(true);
    browser.restored(&pin, Err(Failure::Busy));
    assert_eq!(browser.outcome, Some(Outcome::Failed(Failure::Busy)));
    assert!(browser.running.is_none());
}

#[test]
fn reloading_reads_what_is_on_screen() {
    let mut browser = inside();
    assert_eq!(
        browser.reload(),
        Command::Tree {
            snapshot: "s2".into(),
            path: "/".into()
        }
    );
    browser.up();
    assert_eq!(browser.reload(), Command::Snapshots);
}
