//! What is said of a process that could not be told: the pid and the reason, on stderr.

use std::{io, path::Path, process::Command};

use super::*;

const CHILD: &str = "SYSDECK_OWNERS_CAUSE_CHILD";
/// Not the pid of any process: the kernel's largest is 4194304.
const NOBODY: u32 = 4_194_305;

#[test]
fn a_process_that_is_gone_is_told_from_one_that_cannot_be_read() {
    let gone = [
        io::Error::from(io::ErrorKind::NotFound),
        io::Error::from_raw_os_error(2),
        io::Error::from_raw_os_error(3),
    ];
    for error in gone {
        assert_eq!(cause_of(&error), "is gone (ENOENT or ESRCH)");
    }
    let hidden = [
        io::Error::from_raw_os_error(13),
        io::Error::from_raw_os_error(1),
    ];
    for error in hidden {
        assert_eq!(
            cause_of(&error),
            "is not allowed to be read (EACCES or EPERM)"
        );
    }
    assert_eq!(
        cause_of(&io::Error::from_raw_os_error(5)),
        "could not be read for another reason"
    );
}

#[test]
fn a_process_that_cannot_be_read_says_its_pid_and_why() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "cause_tests::child", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(output.status.success());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains(&format!(
            "sysdeck-owners: pid {NOBODY} could not be told: its link is gone (ENOENT or ESRCH)"
        )),
        "{said}"
    );
}

/// Run by the test above, in a process of its own, to see what it writes.
#[test]
fn child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let verdict = of_process(Path::new("/proc"), NOBODY, ROOT, &["sysdeck"]);
    assert_eq!(verdict, Err(Denied::Unknown));
}
