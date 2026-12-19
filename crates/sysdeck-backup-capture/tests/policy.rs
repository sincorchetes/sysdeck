#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;

use sysdeck_backup_capture::{Policy, PolicyError, load_policy, parse_policy};
use sysdeck_backup_repo::KeepPolicy;
use sysdeck_testutil::TempDir;

fn keep(last: u32, daily: u32, weekly: u32, monthly: u32, yearly: u32) -> Option<KeepPolicy> {
    Some(KeepPolicy::new(last, daily, weekly, monthly, yearly).unwrap())
}

#[test]
fn a_policy_is_a_few_counts_and_the_share_of_a_check() {
    let text =
        "# what to keep\nlast=3\n\ndaily=7\nweekly=4\nmonthly=12\nyearly=2\ncheck_percent=5\n";
    assert_eq!(
        parse_policy(text).unwrap(),
        Policy {
            keep: keep(3, 7, 4, 12, 2),
            check_percent: 5
        }
    );
    assert_eq!(parse_policy("daily=7\n").unwrap().keep, keep(0, 7, 0, 0, 0));
    assert_eq!(
        parse_policy("weekly=0\nlast=1").unwrap().keep,
        keep(1, 0, 0, 0, 0)
    );
    assert_eq!(
        parse_policy("check_percent=100").unwrap(),
        Policy {
            keep: None,
            check_percent: 100
        },
        "a policy with no counts forgets nothing"
    );
    assert_eq!(parse_policy("").unwrap(), Policy::default());
    assert_eq!(parse_policy("# nothing\n\n").unwrap(), Policy::default());
    assert_eq!(
        parse_policy("last=1000").unwrap().keep,
        keep(1000, 0, 0, 0, 0)
    );
    assert_eq!(parse_policy("check_percent=0").unwrap().check_percent, 0);
}

#[test]
fn anything_that_is_not_exactly_the_policy_is_refused_and_nothing_is_done() {
    for bad in [
        "last",
        "last=",
        "=3",
        "last = 3",
        "last=3 ",
        " last=3",
        "last=+3",
        "last=-3",
        "last=03",
        "last=3.5",
        "last=0x3",
        "last=1001",
        "last=99999999999",
        "last=3\nlast=4",
        "last=3\r\n",
        "monthly=0\nyearly=0",
        "last=0",
        "check_percent=101",
        "check_percent=1\ncheck_percent=2",
        "keep_last=3",
        "LAST=3",
        "last=3=4",
        "last=\u{663}",
    ] {
        assert!(parse_policy(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn no_file_is_no_retention_and_a_file_that_is_wrong_is_an_error() {
    let dir = TempDir::new("policy-file");
    let at = dir.path().join("retention");
    assert_eq!(load_policy(&at).unwrap(), Policy::default());
    fs::write(&at, "last=2\ncheck_percent=1\n").unwrap();
    assert_eq!(load_policy(&at).unwrap().keep, keep(2, 0, 0, 0, 0));
    fs::write(&at, "last=banana\n").unwrap();
    assert!(matches!(load_policy(&at), Err(PolicyError::Malformed(_))));
    fs::write(&at, "last=1\n".repeat(1000)).unwrap();
    assert!(load_policy(&at).is_err(), "too long, and repeated");
    fs::write(&at, "#".repeat(5000)).unwrap();
    assert_eq!(load_policy(&at), Err(PolicyError::Unreadable));
    fs::remove_file(&at).unwrap();
    fs::create_dir(&at).unwrap();
    assert_eq!(load_policy(&at), Err(PolicyError::Unreadable));
}
