//! A program that leaves no core file is still one that the probes can tell, and what it starts
//! for the user gets the user's limit back. In a program of its own: the limit is of the whole
//! process.

use std::process::{Command, Stdio};

use rustix::process::{DumpableBehavior, Resource, dumpable_behavior, getrlimit};
use sysdeck_core::hardening::{give_back_core_limit, leave_no_core_file};

/// The soft and the hard limit of a core file of the process `pid`, as the kernel says them.
fn core_limit_of(pid: u32) -> (String, String) {
    let limits = std::fs::read_to_string(format!("/proc/{pid}/limits")).unwrap();
    let line = limits
        .lines()
        .find(|line| line.starts_with("Max core file size"))
        .unwrap();
    let mut words = line["Max core file size".len()..].split_whitespace();
    (
        words.next().unwrap().to_owned(),
        words.next().unwrap().to_owned(),
    )
}

#[test]
fn the_soft_limit_is_zero_the_hard_one_and_the_dumpable_flag_are_as_they_were_and_a_child_gets_the_limit_back()
 {
    let mine = std::process::id();
    let before = core_limit_of(mine);
    // Giving back before anything was lowered does nothing.
    give_back_core_limit(mine);
    assert_eq!(core_limit_of(mine), before);

    leave_no_core_file("a test");

    let after = getrlimit(Resource::Core);
    assert_eq!(after.current, Some(0));
    assert_eq!(core_limit_of(mine), ("0".to_owned(), before.1.clone()));
    // Still a program that others of the user can tell: its file can be read.
    assert_eq!(dumpable_behavior().unwrap(), DumpableBehavior::Dumpable);
    assert!(std::fs::read_link(format!("/proc/{mine}/exe")).is_ok());

    // What it starts has its limit, until it is given the user's back.
    let mut child = Command::new("sleep")
        .arg("30")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    assert_eq!(core_limit_of(child.id()).0, "0");
    give_back_core_limit(child.id());
    assert_eq!(core_limit_of(child.id()), before);
    child.kill().unwrap();
    child.wait().unwrap();
    // One that is gone is not an error, and a number that is no process is not either.
    give_back_core_limit(child.id());
    give_back_core_limit(u32::MAX);
    // Its own limit is still zero.
    assert_eq!(core_limit_of(mine).0, "0");
}
