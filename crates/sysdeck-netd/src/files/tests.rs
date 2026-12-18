//! A change is written over the text it was planned on, and never over an edit made since.

use std::os::unix::fs::{PermissionsExt, symlink};

use sysdeck_testutil::TempDir;

use super::*;

const A: &str = "network:\n  version: 2\n";
const B: &str = "# edited by hand\nnetwork:\n  version: 2\n";
const NEW: &str = "network:\n  version: 2\n  ethernets: {}\n";

struct Rig {
    _dir: TempDir,
    disk: Disk,
    folder: PathBuf,
    state: PathBuf,
}

fn rig() -> Rig {
    let dir = TempDir::new("netd");
    let (folder, state) = (dir.path().join("netplan"), dir.path().join("state"));
    fs::create_dir(&folder).unwrap();
    fs::create_dir(&state).unwrap();
    fs::write(folder.join("50-a.yaml"), A).unwrap();
    fs::write(folder.join("60-b.yaml"), A).unwrap();
    Rig {
        disk: Disk::new(&folder, &state),
        _dir: dir,
        folder,
        state,
    }
}

fn file(name: &str, text: &str) -> File {
    (name.to_owned(), text.to_owned())
}

impl Rig {
    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join(name)).unwrap()
    }

    fn copies(&self) -> usize {
        fs::read_dir(&self.state).unwrap().count()
    }
}

#[test]
fn a_change_over_what_it_was_planned_on_is_written_and_the_planned_text_is_what_is_kept() {
    let rig = rig();
    let planned = rig.disk.read().unwrap();
    rig.disk.write(&planned, &[file("50-a.yaml", NEW)]).unwrap();
    assert_eq!(rig.text("50-a.yaml"), NEW);
    assert_eq!(
        fs::read_to_string(rig.state.join("50-a.yaml.before")).unwrap(),
        A
    );
    rig.disk.revert().unwrap();
    assert_eq!(rig.text("50-a.yaml"), A);
    assert_eq!(rig.copies(), 0);
}

#[test]
fn an_edit_made_between_the_reading_and_the_writing_is_not_written_over() {
    let rig = rig();
    let planned = rig.disk.read().unwrap();
    // netplan, or a hand, changes the file after the plan was made on `A`.
    fs::write(rig.folder.join("50-a.yaml"), B).unwrap();
    let refused = rig.disk.write(&planned, &[file("50-a.yaml", NEW)]);
    assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
    assert_eq!(rig.text("50-a.yaml"), B, "the edit is still there");
    assert_eq!(
        rig.copies(),
        0,
        "no copy of a stale text is left to be put back"
    );
}

#[test]
fn a_change_of_two_files_that_meets_an_edit_in_the_second_puts_back_only_the_first() {
    let rig = rig();
    let planned = rig.disk.read().unwrap();
    fs::write(rig.folder.join("60-b.yaml"), B).unwrap();
    let changed = [file("50-a.yaml", NEW), file("60-b.yaml", NEW)];
    assert!(rig.disk.write(&planned, &changed).is_err());
    assert_eq!(rig.text("50-a.yaml"), A, "what this change wrote is undone");
    assert_eq!(rig.text("60-b.yaml"), B, "what somebody else wrote is not");
    assert_eq!(rig.copies(), 0);
    assert!(!rig.disk.pending());
}

#[test]
fn a_file_that_appeared_since_the_plan_is_not_written_over() {
    let rig = rig();
    let planned = rig.disk.read().unwrap();
    fs::write(rig.folder.join("90-sysdeck.yaml"), B).unwrap();
    let refused = rig.disk.write(&planned, &[file("90-sysdeck.yaml", NEW)]);
    assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
    assert_eq!(rig.text("90-sysdeck.yaml"), B);
}

#[test]
fn a_new_file_is_made_for_the_service_alone_and_taken_away_by_the_undoing() {
    let rig = rig();
    let planned = rig.disk.read().unwrap();
    rig.disk
        .write(&planned, &[file("90-sysdeck.yaml", NEW)])
        .unwrap();
    let mode = fs::metadata(rig.folder.join("90-sysdeck.yaml"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(rig.disk.pending());
    rig.disk.revert().unwrap();
    assert!(!rig.folder.join("90-sysdeck.yaml").exists());
}

#[test]
fn what_is_not_a_file_of_netplan_or_is_too_big_is_never_written() {
    let rig = rig();
    let planned = rig.disk.read().unwrap();
    for name in ["x.txt", ".hidden.yaml", "a/b.yaml"] {
        assert!(
            rig.disk.write(&planned, &[file(name, NEW)]).is_err(),
            "{name}"
        );
    }
    let big = "#".repeat(MAX_FILE as usize + 1);
    assert!(
        rig.disk
            .write(&planned, &[file("50-a.yaml", &big)])
            .is_err()
    );
    assert_eq!(rig.text("50-a.yaml"), A);
    assert_eq!(rig.copies(), 0);
    let exact = "#".repeat(MAX_FILE as usize);
    rig.disk
        .write(&planned, &[file("50-a.yaml", &exact)])
        .unwrap();
}

#[test]
fn a_file_of_the_most_that_is_allowed_is_compared_whole_and_written() {
    let rig = rig();
    let exact = "#".repeat(MAX_FILE as usize);
    fs::write(rig.folder.join("50-a.yaml"), &exact).unwrap();
    let planned = rig.disk.read().unwrap();
    rig.disk.write(&planned, &[file("50-a.yaml", NEW)]).unwrap();
    assert_eq!(rig.text("50-a.yaml"), NEW);
}

#[test]
fn undoing_takes_away_what_is_not_there_any_more_and_says_what_it_cannot() {
    let rig = rig();
    let planned = rig.disk.read().unwrap();
    rig.disk
        .write(&planned, &[file("90-sysdeck.yaml", NEW)])
        .unwrap();
    // Somebody took the new file away already: there is nothing left to take away.
    fs::remove_file(rig.folder.join("90-sysdeck.yaml")).unwrap();
    rig.disk.revert().unwrap();
    assert!(!rig.disk.pending());
    // A file that cannot be taken away is an error, and the copy stays to try again.
    rig.disk
        .write(&planned, &[file("90-sysdeck.yaml", NEW)])
        .unwrap();
    fs::remove_file(rig.folder.join("90-sysdeck.yaml")).unwrap();
    fs::create_dir(rig.folder.join("90-sysdeck.yaml")).unwrap();
    assert!(rig.disk.revert().is_err());
    assert!(rig.disk.pending());
}

#[test]
fn a_link_is_not_followed_where_a_file_is_written() {
    let rig = rig();
    let planned = rig.disk.read().unwrap();
    let outside = rig.folder.join("../outside");
    fs::write(&outside, A).unwrap();
    fs::remove_file(rig.folder.join("60-b.yaml")).unwrap();
    symlink(&outside, rig.folder.join("60-b.yaml")).unwrap();
    assert!(rig.disk.write(&planned, &[file("60-b.yaml", NEW)]).is_err());
    assert_eq!(fs::read_to_string(&outside).unwrap(), A);
}
