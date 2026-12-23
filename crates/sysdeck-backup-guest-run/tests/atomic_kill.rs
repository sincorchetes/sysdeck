//! A writer that is killed at any moment leaves the file as one whole version, never a part of one.
//!
//! The test runs itself again as the writer (the way the tests of `sysdeck-wm` do) and kills it with
//! SIGKILL at moments that differ from one round to the next. What this cannot show is a cut of the
//! power: the order of the `fsync`s is argued in the code, not tried here.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use sysdeck_backup_guest_run::StateDir;
use sysdeck_testutil::TempDir;

const DIR: &str = "GUEST_RUN_KILL_DIR";

/// Version `n`: a first line that says how many lines follow, and that many lines of `n`, as long as
/// the version says, so that a cut in the middle cannot look whole.
fn version(n: u64) -> String {
    let lines = 1 + (n * 37) % 400;
    let filler = "x".repeat(usize::try_from(n % 50).unwrap());
    let mut text = format!("v={n} lines={lines}\n");
    for _ in 0..lines {
        text.push_str(&format!("{n} {filler}\n"));
    }
    text
}

/// Whole: the number of lines is the one that the first line says, and every one is of its version.
fn whole(text: &str) -> bool {
    let mut lines = text.lines();
    let Some(head) = lines.next() else {
        return false;
    };
    let Some((v, count)) = head
        .strip_prefix("v=")
        .and_then(|rest| rest.split_once(" lines="))
    else {
        return false;
    };
    let (Ok(_), Ok(count)) = (v.parse::<u64>(), count.parse::<usize>()) else {
        return false;
    };
    let body: Vec<&str> = lines.collect();
    body.len() == count
        && body.iter().all(|line| line.split(' ').next() == Some(v))
        && text.ends_with('\n')
}

/// Not a test of its own: the writer that the next one starts and kills.
#[test]
fn child_writer() {
    let Ok(dir) = std::env::var(DIR) else {
        return;
    };
    let state = StateDir::open(dir.as_ref()).unwrap();
    let mut n: u64 = 0;
    loop {
        n += 1;
        state
            .write_atomic("last", version(n).as_bytes(), 0o644)
            .unwrap();
    }
}

#[test]
fn a_writer_killed_at_any_moment_leaves_a_whole_version() {
    let dir = TempDir::new("guest-run-kill");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let me = std::env::current_exe().unwrap();
    let mut seen = 0;
    for round in 0u64..30 {
        let mut child = Command::new(&me)
            .args(["--exact", "child_writer", "--nocapture", "--test-threads=1"])
            .env(DIR, dir.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(40 + (round * 7919) % 90));
        child.kill().unwrap();
        child.wait().unwrap();
        for entry in fs::read_dir(dir.path()).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(["last", "last.new"].contains(&name.as_str()), "{name}");
        }
        if let Ok(text) = fs::read_to_string(dir.path().join("last")) {
            assert!(whole(&text), "round {round}: a part of a version");
            seen += 1;
        }
    }
    assert!(
        seen >= 15,
        "the writer was killed before it wrote in {} rounds",
        30 - seen
    );
    // Whatever the last one left, the next writer takes it over.
    let state = StateDir::open(dir.path()).unwrap();
    state
        .write_atomic("last", version(1).as_bytes(), 0o644)
        .unwrap();
    assert!(whole(&fs::read_to_string(dir.path().join("last")).unwrap()));
    assert!(!dir.path().join("last.new").exists());
}

#[test]
fn what_counts_as_whole_is_exact() {
    assert!(whole(&version(1)));
    assert!(whole(&version(399)));
    let text = version(7);
    assert!(!whole(&text[..text.len() - 1]));
    assert!(!whole(&text[..text.len() / 2]));
    assert!(!whole(""));
    assert!(!whole(&format!("{text}7 extra\n")));
    assert!(!whole(&text.replacen("\n7 ", "\n8 ", 1)));
}
