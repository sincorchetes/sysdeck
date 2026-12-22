#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use sysdeck_backup_state::{
    How, Maintained, StateError, Verdict, read_maintained, write_maintained,
};
use sysdeck_testutil::TempDir;

fn round(how: How) -> Maintained {
    Maintained {
        at: 1_700_000_000,
        how,
        check: Verdict::Ok,
        restore: Verdict::Failed,
    }
}

#[test]
fn a_record_is_one_line_with_a_fixed_order() {
    assert_eq!(
        round(How::Attention).encode(),
        "maintained at=1700000000 how=attention check=ok restore=failed\n"
    );
    let none = Maintained {
        at: 0,
        how: How::Later,
        check: Verdict::NotRun,
        restore: Verdict::NotRun,
    };
    assert_eq!(
        none.encode(),
        "maintained at=0 how=later check=- restore=-\n"
    );
}

#[test]
fn every_record_reads_back_as_it_was_written() {
    for how in [How::Well, How::Later, How::Attention, How::Interrupted] {
        for check in [Verdict::Ok, Verdict::Failed, Verdict::NotRun] {
            for restore in [Verdict::Ok, Verdict::Failed, Verdict::NotRun] {
                let one = Maintained {
                    at: 42,
                    how,
                    check,
                    restore,
                };
                assert_eq!(Maintained::decode(&one.encode()), Ok(one));
            }
        }
    }
}

#[test]
fn only_a_round_that_found_something_or_was_cut_is_failing() {
    assert!(round(How::Attention).is_failing());
    assert!(round(How::Interrupted).is_failing());
    assert!(!round(How::Well).is_failing());
    assert!(!round(How::Later).is_failing());
}

#[test]
fn anything_that_is_not_exactly_the_record_is_refused() {
    let good = "maintained at=5 how=well check=ok restore=-\n";
    assert!(Maintained::decode(good).is_ok());
    for bad in [
        "",
        "\n",
        "maintained at=5 how=well check=ok restore=-",
        "maintained at=5 how=well check=ok restore=-\n\n",
        "maintained at=5 how=well check=ok restore=-\nmaintained at=6 how=well check=ok restore=-\n",
        "maintained  at=5 how=well check=ok restore=-\n",
        "maintained at=5 how=well check=ok restore=- extra=1\n",
        "maintained at=5 how=well check=ok\n",
        "maintained how=well at=5 check=ok restore=-\n",
        "maintained at=05 how=well check=ok restore=-\n",
        "maintained at=-5 how=well check=ok restore=-\n",
        "maintained at= how=well check=ok restore=-\n",
        "maintained at=123456789012345678901 how=well check=ok restore=-\n",
        "maintained at=18446744073709551616 how=well check=ok restore=-\n",
        "maintained at=5 how=fine check=ok restore=-\n",
        "maintained at=5 how=well check=yes restore=-\n",
        "maintained at=5 how=well check=ok restore=maybe\n",
        "state at=5 how=well check=ok restore=-\n",
    ] {
        assert!(Maintained::decode(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_record_is_written_readable_by_others_and_read_back() {
    let dir = TempDir::new("maintained");
    let file = dir.path().join("last");
    assert_eq!(read_maintained(&file), Ok(None));
    write_maintained(&file, &round(How::Interrupted)).unwrap();
    assert_eq!(read_maintained(&file), Ok(Some(round(How::Interrupted))));
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644);
    // The newest word replaces the older one, and no staging file is left.
    write_maintained(&file, &round(How::Well)).unwrap();
    assert_eq!(read_maintained(&file), Ok(Some(round(How::Well))));
    assert!(!dir.path().join("last.new").exists());
}

#[test]
fn a_mode_cut_by_the_umask_is_still_readable() {
    let dir = TempDir::new("maintained-umask");
    let file = dir.path().join("last");
    // A file left by an earlier writer with a stricter mode is replaced by one that others can read.
    fs::write(dir.path().join("last.new"), "old").unwrap();
    fs::set_permissions(
        dir.path().join("last.new"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    write_maintained(&file, &round(How::Well)).unwrap();
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o644
    );
}

#[test]
fn a_record_that_is_not_one_is_an_error_and_a_link_is_not_followed() {
    let dir = TempDir::new("maintained-bad");
    let file = dir.path().join("last");
    fs::write(&file, "nonsense\n").unwrap();
    assert!(matches!(
        read_maintained(&file),
        Err(StateError::Malformed(_))
    ));
    fs::write(&file, "x".repeat(300)).unwrap();
    assert!(matches!(
        read_maintained(&file),
        Err(StateError::Malformed(_))
    ));
    let target = dir.path().join("target");
    fs::write(&target, round(How::Well).encode()).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert_eq!(read_maintained(&link), Err(StateError::Io));
}
