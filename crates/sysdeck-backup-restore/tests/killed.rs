//! A restore that is killed at each step of the sequence (a real process, ended with `abort`, so that
//! nothing is cleaned up on its way out): what is left on the disk is looked at, and it must be
//! nothing that anybody could use under its name, no special bit anywhere and no folder open that is
//! not whole; and the temporary names that it left must all be taken by the sweep.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::Command;

use common::{tree, world};
use sysdeck_backup_repo::Record;
use sysdeck_backup_restore::{Dir, Observer, RestoreError, Step, remove_all, restore, sweep};

const SIGABRT: i32 = 6;

/// A folder with a file that has every bad bit, a link and a folder of its own with another.
fn records() -> Vec<(&'static str, Record)> {
    vec![
        ("top/a", Record::file(b"AAAA").mode(0o4777)),
        ("top/l", Record::symlink("a")),
        ("top/sub/b", Record::file(b"BBBBBB").mode(0o1777)),
        ("top/sub", Record::folder().mode(0o2777)),
    ]
}

struct Abort {
    step: Step,
    nth: u32,
    seen: u32,
}

impl Observer for Abort {
    fn at(&mut self, step: Step) {
        if step == self.step {
            self.seen += 1;
            if self.seen == self.nth {
                std::process::abort();
            }
        }
    }
}

fn step_named(name: &str) -> Step {
    match name {
        "Planned" => Step::Planned,
        "DirMade" => Step::DirMade,
        "StagingCreated" => Step::StagingCreated,
        "ContentWritten" => Step::ContentWritten,
        "ModeSet" => Step::ModeSet,
        "Renamed" => Step::Renamed,
        "LinkMade" => Step::LinkMade,
        _ => Step::DirFinalized,
    }
}

/// Not a test of its own: it is what the child process runs, and it does nothing unless it is told to.
#[test]
fn child_entry() {
    let (Ok(step), Ok(nth), Ok(out)) = (
        std::env::var("RESTORE_KILL_STEP"),
        std::env::var("RESTORE_KILL_NTH"),
        std::env::var("RESTORE_KILL_OUT"),
    ) else {
        return;
    };
    let w = world(&records());
    let target = Dir::open(Path::new(&out)).unwrap();
    let mut abort = Abort {
        step: step_named(&step),
        nth: nth.parse().unwrap(),
        seen: 0,
    };
    let _ = restore(&w.repo, &w.request("top"), &target, &mut abort);
}

fn kill_at(step: &str, nth: u32, out: &Path) -> std::process::ExitStatus {
    Command::new(std::env::current_exe().unwrap())
        .args(["child_entry", "--exact", "--nocapture", "--test-threads=1"])
        .env("RESTORE_KILL_STEP", step)
        .env("RESTORE_KILL_NTH", nth.to_string())
        .env("RESTORE_KILL_OUT", out)
        .output()
        .unwrap()
        .status
}

/// Everything that a kill must never leave, looked at on the disk.
fn assert_nothing_usable(out: &Path, label: &str) {
    for (path, kind) in tree(out) {
        let full = out.join(&path);
        let meta = fs::symlink_metadata(&full).unwrap();
        if kind == 'l' {
            continue; // a link has no mode of its own: every link says 0777, and nobody follows it
        }
        let mode = meta.permissions().mode() & 0o7777;
        assert_eq!(
            mode & 0o7002,
            0,
            "{label}: {path} has a special bit or write for everybody ({mode:o})"
        );
        let name = path.rsplit('/').next().unwrap();
        match kind {
            'd' => assert!(
                mode == 0o700 || mode == 0o775,
                "{label}: the folder {path} is neither closed nor whole ({mode:o})"
            ),
            'f' if name.starts_with(".sysdeck-restore-") => {}
            'f' => {
                let wanted: &[u8] = if name == "a" { b"AAAA" } else { b"BBBBBB" };
                assert_eq!(
                    fs::read(&full).unwrap(),
                    wanted,
                    "{label}: {path} has its name and is not whole"
                );
                assert_eq!(mode, 0o775, "{label}: {path} has its name and not its mode");
            }
            _ => {}
        }
        assert_eq!(
            meta.uid(),
            fs::metadata(out).unwrap().uid(),
            "{label}: {path}"
        );
    }
}

#[test]
fn a_kill_at_each_step_leaves_nothing_that_is_usable_and_what_it_left_is_taken() {
    let cases = [
        ("Planned", 1),
        ("DirMade", 1),
        ("DirMade", 2),
        ("StagingCreated", 1),
        ("StagingCreated", 2),
        ("ContentWritten", 1),
        ("ContentWritten", 2),
        ("ModeSet", 1),
        ("ModeSet", 2),
        ("Renamed", 1),
        ("Renamed", 2),
        ("LinkMade", 1),
        ("DirFinalized", 1),
        ("DirFinalized", 2),
    ];
    for (step, nth) in cases {
        let label = format!("{step} #{nth}");
        let w = world(&records());
        let status = kill_at(step, nth, &w.out());
        assert_eq!(
            status.signal(),
            Some(SIGABRT),
            "{label}: the process was not killed at the step: {status:?}"
        );
        if step == "StagingCreated" {
            let name = format!(".sysdeck-restore-00000000000000ab-{nth}");
            let there = tree(&w.out()).iter().any(|(p, _)| p.ends_with(&name));
            assert!(there, "{label}: the temporary name is not {name}");
        }
        assert_nothing_usable(&w.out(), &label);
        // The sweep takes every temporary name, and only those.
        let before = tree(&w.out());
        let staging = before
            .iter()
            .filter(|(p, k)| *k == 'f' && p.contains(".sysdeck-restore-"))
            .count() as u64;
        let target = Dir::open(&w.out()).unwrap();
        assert_eq!(sweep(&target), Ok(staging), "{label}");
        let after = tree(&w.out());
        assert!(
            after.iter().all(|(p, _)| !p.contains(".sysdeck-restore-")),
            "{label}: {after:?}"
        );
        assert_eq!(
            after.len(),
            before.len() - staging as usize,
            "{label}: the sweep took only what was ours"
        );
        assert_nothing_usable(&w.out(), &label);
        // A restore does not go on over what is left; the folder is emptied, and then it is whole.
        if !after.is_empty() {
            assert_eq!(w.restore("top"), Err(RestoreError::NotEmpty), "{label}");
        }
        remove_all(&target).unwrap();
        assert!(tree(&w.out()).is_empty(), "{label}");
        let report = w.restore("top").unwrap();
        assert_eq!(
            (report.files, report.folders, report.links),
            (2, 2, 1),
            "{label}"
        );
        assert_nothing_usable(&w.out(), &label);
    }
}
