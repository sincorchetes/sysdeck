#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use sysdeck_backup_snap::LvmName;
use sysdeck_backup_state::{Outcome, StateError, VolumeState, read, record, write};
use sysdeck_testutil::TempDir;

fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

#[test]
fn an_attempt_leaves_what_the_next_one_needs() {
    let first = VolumeState::default().after(100, Outcome::Offline);
    assert_eq!(first.since, Some(100));
    assert_eq!(
        (first.ok, first.failed, first.last),
        (None, None, Some((100, Outcome::Offline)))
    );
    let failed = first.after(200, Outcome::Failed);
    assert_eq!(
        (failed.ok, failed.failed, failed.since),
        (None, Some(200), Some(100))
    );
    let done = failed.after(300, Outcome::Done);
    assert_eq!(
        (done.ok, done.failed, done.last),
        (Some(300), Some(200), Some((300, Outcome::Done)))
    );
    let busy = done.after(400, Outcome::Busy);
    assert_eq!(
        (busy.ok, busy.failed, busy.last),
        (Some(300), Some(200), Some((400, Outcome::Busy)))
    );
    assert_eq!(busy.since, Some(100), "the first sight is never moved");
}

#[test]
fn a_record_is_one_strict_line_that_reads_back_the_same() {
    let state = VolumeState {
        ok: Some(1_800_000_000),
        failed: None,
        last: Some((1_800_003_600, Outcome::Offline)),
        since: Some(1_700_000_000),
    };
    let text = state.encode();
    assert_eq!(
        text,
        "state since=1700000000 ok=1800000000 failed=- last=1800003600 outcome=offline\n"
    );
    assert_eq!(VolumeState::decode(&text).unwrap(), state);
    assert_eq!(
        VolumeState::default().encode(),
        "state since=- ok=- failed=- last=- outcome=-\n"
    );
    assert_eq!(
        VolumeState::decode(&VolumeState::default().encode()).unwrap(),
        VolumeState::default()
    );
    for outcome in [
        Outcome::Done,
        Outcome::Failed,
        Outcome::Offline,
        Outcome::Busy,
    ] {
        let one = VolumeState::default().after(5, outcome);
        assert_eq!(
            VolumeState::decode(&one.encode()).unwrap(),
            one,
            "{outcome:?}"
        );
        assert_eq!(Outcome::parse(outcome.word()).unwrap(), outcome);
    }
}

#[test]
fn anything_that_is_not_exactly_a_record_is_not_one() {
    let good = "state since=1 ok=2 failed=- last=3 outcome=done\n";
    assert!(VolumeState::decode(good).is_ok());
    for bad in [
        "",
        "state since=1 ok=2 failed=- last=3 outcome=done",
        "state since=1 ok=2 failed=- last=3 outcome=done\n\n",
        "state since=1 ok=2 failed=- last=3 outcome=done\nmore\n",
        "state since=1 ok=2 failed=- last=3 outcome=done extra\n",
        "state since=1 ok=2 failed=- last=3 outcome=done\r\n",
        "state ok=2 since=1 failed=- last=3 outcome=done\n",
        "states since=1 ok=2 failed=- last=3 outcome=done\n",
        "state since=01 ok=2 failed=- last=3 outcome=done\n",
        "state since=-1 ok=2 failed=- last=3 outcome=done\n",
        "state since=1 ok= failed=- last=3 outcome=done\n",
        "state since=1 ok=2 failed=- last=3 outcome=fine\n",
        "state since=1 ok=2 failed=- last=- outcome=done\n",
        "state since=1 ok=2 failed=- last=3 outcome=-\n",
        "state since=1 ok=99999999999999999999999 failed=- last=3 outcome=done\n",
        "state  since=1 ok=2 failed=- last=3 outcome=done\n",
    ] {
        assert!(VolumeState::decode(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_state_of_each_volume_is_a_file_of_its_own_written_whole() {
    let dir = TempDir::new("state-store");
    let (vg, lv) = (name("vg0"), name("home"));
    assert_eq!(read(dir.path(), &vg, &lv), Ok(None), "nothing yet");
    let state = record(dir.path(), &vg, &lv, 1000, Outcome::Done).unwrap();
    assert_eq!(read(dir.path(), &vg, &lv).unwrap(), Some(state));
    let file = dir.path().join("vg0~home");
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o640,
        "the group reads it, nobody else"
    );
    assert!(
        !dir.path().join("vg0~home.new").exists(),
        "nothing is left beside it"
    );
    let again = record(dir.path(), &vg, &lv, 2000, Outcome::Failed).unwrap();
    assert_eq!(
        (again.ok, again.failed, again.since),
        (Some(1000), Some(2000), Some(1000))
    );
    // Another volume, which has the same names in another order, is another file.
    assert_eq!(read(dir.path(), &lv, &vg), Ok(None));
    record(dir.path(), &name("vg0"), &name("data"), 5, Outcome::Offline).unwrap();
    assert_eq!(read(dir.path(), &name("vg0.home"), &name("x")), Ok(None));
    let mut names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["vg0~data", "vg0~home"]);
}

#[test]
fn a_record_that_cannot_be_read_is_an_error_to_read_and_is_replaced_by_the_next_run() {
    let dir = TempDir::new("state-bad");
    let (vg, lv) = (name("vg0"), name("home"));
    let file = dir.path().join("vg0~home");
    fs::write(&file, "garbage\n").unwrap();
    assert!(matches!(
        read(dir.path(), &vg, &lv),
        Err(StateError::Malformed(_))
    ));
    fs::write(&file, "x".repeat(513)).unwrap();
    assert!(
        matches!(read(dir.path(), &vg, &lv), Err(StateError::Malformed(_))),
        "too long"
    );
    let state = record(dir.path(), &vg, &lv, 7, Outcome::Done).unwrap();
    assert_eq!(
        state.ok,
        Some(7),
        "a damaged file does not stop the backups"
    );
    assert_eq!(read(dir.path(), &vg, &lv).unwrap(), Some(state));
}

#[test]
fn a_link_is_not_followed_and_a_folder_that_is_not_there_is_an_error() {
    let dir = TempDir::new("state-link");
    let (vg, lv) = (name("vg0"), name("home"));
    fs::write(
        dir.path().join("elsewhere"),
        "state since=1 ok=2 failed=- last=3 outcome=done\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(dir.path().join("elsewhere"), dir.path().join("vg0~home")).unwrap();
    assert_eq!(read(dir.path(), &vg, &lv), Err(StateError::Io));
    fs::remove_file(dir.path().join("vg0~home")).unwrap();
    assert_eq!(
        write(&dir.path().join("none"), &vg, &lv, &VolumeState::default()),
        Err(StateError::Io)
    );
    assert_eq!(read(&dir.path().join("none"), &vg, &lv), Ok(None));
}

mod sources {
    use sysdeck_backup_snap::Source;
    use sysdeck_backup_state::{Outcome, VolumeState, read_of, record_of, write_of};
    use sysdeck_testutil::TempDir;

    fn source(text: &str) -> Source {
        Source::parse(text).unwrap()
    }

    #[test]
    fn a_dataset_has_its_record_and_a_volume_the_one_it_always_had() {
        let dir = TempDir::new("sources");
        let (data, tank) = (source("vg0/data"), source("zfs:tank/data"));
        assert_eq!(read_of(dir.path(), &tank).unwrap(), None);
        record_of(dir.path(), &tank, 100, Outcome::Done).unwrap();
        record_of(dir.path(), &data, 200, Outcome::Failed).unwrap();
        assert_eq!(read_of(dir.path(), &tank).unwrap().unwrap().ok, Some(100));
        assert_eq!(read_of(dir.path(), &data).unwrap().unwrap().ok, None);
        let mut files: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(files, ["vg0~data", "zfs=tank~data"]);
    }

    #[test]
    fn a_subvolume_has_its_own_record_besides_a_volume_and_a_dataset() {
        let dir = TempDir::new("sources-btrfs");
        let uuid = "3b2c7e0a-91d4-4f6b-8a15-0c9e7d2f4b61";
        let home = source(&format!("btrfs:{uuid}/@home"));
        let var = source(&format!("btrfs:{uuid}/@/var"));
        for (one, at) in [(&home, 1), (&var, 2), (&source("vg0/data"), 3)] {
            record_of(dir.path(), one, at, Outcome::Done).unwrap();
        }
        assert_eq!(read_of(dir.path(), &home).unwrap().unwrap().ok, Some(1));
        assert_eq!(read_of(dir.path(), &var).unwrap().unwrap().ok, Some(2));
        let mut files: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(
            files,
            [
                format!("btrfs={uuid}~@home"),
                format!("btrfs={uuid}~@~var"),
                "vg0~data".to_owned()
            ]
        );
    }

    #[test]
    fn two_sources_with_names_that_look_alike_never_share_a_record() {
        let dir = TempDir::new("alike");
        let all = [
            "vg0/zfs",
            "zfs/tank",
            "zfs:tank",
            "zfs:tank/a",
            "zfs:tank/a/b",
            "vg0/a",
        ];
        for (n, text) in all.iter().enumerate() {
            let state = VolumeState {
                ok: Some(n as u64 + 1),
                ..VolumeState::default()
            };
            write_of(dir.path(), &source(text), &state).unwrap();
        }
        for (n, text) in all.iter().enumerate() {
            let seen = read_of(dir.path(), &source(text)).unwrap().unwrap();
            assert_eq!(seen.ok, Some(n as u64 + 1), "{text}");
        }
    }
}
