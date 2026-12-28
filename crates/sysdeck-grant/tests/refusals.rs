//! What is refused: a symbolic link anywhere, rules or a record that are not their owner's alone,
//! and files that are not of the shape they must have. Nothing is changed when it is.

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::os::unix::fs::symlink;

use common::Rig;
use sysdeck_grant::{Error, Grant, disable, enable, state};
use sysdeck_testutil::TempDir;

fn nothing_was_given(rig: &Rig, grant: Grant) {
    assert!(!rig.exists(&rig.applied(grant)), "no rules were copied");
    assert!(!rig.exists(&rig.record(grant)), "no record was written");
}

#[test]
fn a_link_where_a_path_of_the_grant_is_stops_enable() {
    let rig = Rig::fresh();
    let outside = TempDir::new("grant-out");
    fs::write(outside.path().join("shadow"), b"").unwrap();
    symlink(outside.path().join("shadow"), rig.at("/etc/gshadow")).unwrap();
    let mut fake = rig.fake();
    let failed = enable(&rig.layout, Grant::Groupd, &mut fake).unwrap_err();
    assert!(
        matches!(&failed, Error::Link(path) if path.to_str() == Some("/etc/gshadow")),
        "{failed}"
    );
    assert!(fake.calls.is_empty());
    nothing_was_given(&rig, Grant::Groupd);
    assert_eq!(rig.mode("/etc/group"), 0o644);
}

#[test]
fn a_link_in_place_of_a_folder_of_the_tool_is_not_followed() {
    let outside = TempDir::new("grant-out");
    for folder in [
        "/etc/tmpfiles.d",
        "/var/lib/sysdeck",
        "/usr/share/sysdeck/grants",
    ] {
        let rig = Rig::fresh();
        let at = rig.at(folder);
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        symlink(outside.path(), &at).unwrap();
        let mut fake = rig.fake();
        let failed = enable(&rig.layout, Grant::Groupd, &mut fake).unwrap_err();
        assert!(matches!(failed, Error::Link(_)), "{folder}: {failed}");
        assert!(fake.calls.is_empty(), "{folder}");
        assert_eq!(rig.mode("/etc/group"), 0o644, "{folder}");
        assert!(matches!(
            disable(&rig.layout, Grant::Groupd),
            Err(Error::Link(_))
        ));
    }
    let left: Vec<_> = fs::read_dir(outside.path()).unwrap().collect();
    assert!(left.is_empty(), "nothing was written through a link");
}

#[test]
fn a_link_put_where_a_granted_file_was_is_skipped_and_the_record_is_kept() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap();
    let outside = TempDir::new("grant-out");
    let target = outside.path().join("shadow");
    fs::write(&target, b"").unwrap();
    fs::remove_file(rig.at("/etc/gshadow")).unwrap();
    symlink(&target, rig.at("/etc/gshadow")).unwrap();
    let mode_of_target = || std::os::unix::fs::MetadataExt::mode(&fs::metadata(&target).unwrap());
    let was = mode_of_target();

    let done = disable(&rig.layout, Grant::Groupd).unwrap();
    assert_eq!(done.skipped, ["/etc/gshadow"]);
    assert_eq!((done.restored, done.taken_back), (1, 0));
    assert_eq!(rig.mode("/etc/group"), 0o644, "the rest is put back");
    assert_eq!(
        mode_of_target(),
        was,
        "what the link points to is not touched"
    );
    assert!(!rig.exists(&rig.applied(Grant::Groupd)));
    assert!(rig.exists(&rig.record(Grant::Groupd)), "to try again");

    fs::remove_file(rig.at("/etc/gshadow")).unwrap();
    let again = disable(&rig.layout, Grant::Groupd).unwrap();
    assert!(again.skipped.is_empty());
    assert!(!rig.exists(&rig.record(Grant::Groupd)));
}

#[test]
fn rules_that_are_not_their_owners_alone_are_not_believed() {
    let rig = Rig::fresh();
    let source = rig.layout.source(Grant::Groupd);
    let text = fs::read_to_string(rig.at(source.to_str().unwrap())).unwrap();
    for mode in [0o664, 0o646, 0o666] {
        rig.put(source.to_str().unwrap(), mode, &text);
        let mut fake = rig.fake();
        let failed = enable(&rig.layout, Grant::Groupd, &mut fake).unwrap_err();
        assert!(
            matches!(&failed, Error::Untrusted(path) if *path == source),
            "{mode:o}: {failed}"
        );
        assert!(matches!(
            state(&rig.layout, Grant::Groupd),
            Err(Error::Untrusted(_))
        ));
        assert!(fake.calls.is_empty());
        nothing_was_given(&rig, Grant::Groupd);
    }
    rig.put(source.to_str().unwrap(), 0o644, &text);
    let mut another = rig.layout.clone();
    another.owner += 1;
    assert!(matches!(
        enable(&another, Grant::Groupd, &mut rig.fake()),
        Err(Error::Untrusted(_))
    ));
    assert!(matches!(
        disable(&another, Grant::Groupd),
        Err(Error::Untrusted(_))
    ));
}

#[test]
fn rules_of_another_shape_are_a_fault_of_the_file() {
    let rig = Rig::fresh();
    let source = rig.layout.source(Grant::Groupd);
    let cases: [&[u8]; 3] = [
        b"z /etc/group 0664 - sysdeck-group -\nL /etc/group - - - - /tmp/x\n",
        b"z /etc/shadow 4755 root sysdeck-group -\n",
        b"z /etc/group 0664 - sysdeck-group -\n\xff\n",
    ];
    for text in cases {
        fs::write(rig.at(source.to_str().unwrap()), text).unwrap();
        let failed = enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap_err();
        assert!(
            matches!(&failed, Error::Rules { file, .. } if *file == source),
            "{failed}"
        );
        nothing_was_given(&rig, Grant::Groupd);
    }
    fs::remove_file(rig.at(source.to_str().unwrap())).unwrap();
    assert!(matches!(
        enable(&rig.layout, Grant::Groupd, &mut rig.fake()),
        Err(Error::Io { .. })
    ));
}

#[test]
fn a_record_that_is_not_one_stops_both_before_anything_is_changed() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap();
    let record = rig.record(Grant::Groupd);
    let good = fs::read_to_string(rig.at(&record)).unwrap();

    for (bad, mode) in [
        ("sysdeck-grant before 1\n0 0 644 /etc/group\n", 0o600),
        ("", 0o600),
        ("sysdeck-grant before 1\n\u{fffd}", 0o600),
    ] {
        rig.put(&record, mode, bad);
        let failed = disable(&rig.layout, Grant::Groupd).unwrap_err();
        assert!(
            matches!(&failed, Error::Record(path, _) if path.to_str() == Some(record.as_str())),
            "{failed}"
        );
        assert!(matches!(
            enable(&rig.layout, Grant::Groupd, &mut rig.fake()),
            Err(Error::Record(..))
        ));
        assert!(rig.exists(&rig.applied(Grant::Groupd)), "still on");
        assert_eq!(rig.mode("/etc/group"), 0o664);
    }
    fs::write(rig.at(&record), b"sysdeck-grant before 1\n\xff\n").unwrap();
    assert!(matches!(
        disable(&rig.layout, Grant::Groupd),
        Err(Error::Record(_, "it is not text"))
    ));

    rig.put(&record, 0o660, &good);
    assert!(matches!(
        disable(&rig.layout, Grant::Groupd),
        Err(Error::Untrusted(_))
    ));
    assert_eq!(rig.mode("/etc/group"), 0o664);

    rig.put(&record, 0o600, &good);
    assert_eq!(disable(&rig.layout, Grant::Groupd).unwrap().restored, 2);
}

#[test]
fn a_record_that_cannot_be_read_is_not_taken_for_no_record() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap();
    let record = rig.record(Grant::Groupd);
    fs::remove_file(rig.at(&record)).unwrap();
    fs::create_dir(rig.at(&record)).unwrap();
    let failed = disable(&rig.layout, Grant::Groupd).unwrap_err();
    assert!(
        matches!(&failed, Error::Io { path, .. } if path.to_str() == Some(record.as_str())),
        "{failed}"
    );
    assert!(rig.exists(&rig.applied(Grant::Groupd)), "still on");
    assert_eq!(rig.mode("/etc/group"), 0o664);
}
