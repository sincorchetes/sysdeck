//! The protocol of the classes of Btrfs: the lines, who serves each, and what a class answers.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod btrfs_support;
mod common;

use btrfs_support::*;
use common::path;

use sysdeck_backup_wire::{BtrfsRequest, Class};

#[test]
fn each_request_is_the_line_it_is_and_reads_back_as_it_was() {
    let all = [
        (
            BtrfsRequest::Inspect {
                top: top(),
                fs: fs(),
                subvolume: subvolume(),
            },
            format!("binspect top={TOP} fs={FS} subvolume=@home"),
            Class::BtrfsSnapshot,
        ),
        (
            BtrfsRequest::Create {
                top: top(),
                fs: fs(),
                subvolume: subvolume(),
                pin: pin(),
                name: name(),
            },
            format!("bcreate top={TOP} fs={FS} subvolume=@home id=256 uuid={HOME} name={NAME}"),
            Class::BtrfsSnapshot,
        ),
        (
            BtrfsRequest::Destroy {
                top: top(),
                snap: snap(259),
            },
            format!("bdestroy {} top={TOP}", snap_fields(259)),
            Class::BtrfsSnapshot,
        ),
        (
            BtrfsRequest::Ours {
                top: top(),
                fs: fs(),
            },
            format!("bours top={TOP} fs={FS}"),
            Class::BtrfsSnapshot,
        ),
        (
            BtrfsRequest::MountTop {
                fs: fs(),
                at: top(),
            },
            format!("bmounttop fs={FS} at={TOP}"),
            Class::BtrfsMount,
        ),
        (
            BtrfsRequest::MountSnapshot {
                top: top(),
                snap: snap(259),
                at: at(),
            },
            format!("bmountsnap {} top={TOP} at={AT}", snap_fields(259)),
            Class::BtrfsMount,
        ),
        (
            BtrfsRequest::Unmount(at()),
            format!("bunmount at={AT}"),
            Class::BtrfsMount,
        ),
        (
            BtrfsRequest::Mounted(path("/run/sysdeck-backup-mnt")),
            "bmounted dir=/run/sysdeck-backup-mnt".to_owned(),
            Class::BtrfsMount,
        ),
    ];
    for (request, text, class) in all {
        assert_eq!(request.encode().unwrap(), format!("{text}\n"));
        assert_eq!(BtrfsRequest::decode(&text).unwrap(), request);
        assert_eq!(request.class(), class, "{text}");
        assert!(text.starts_with(request.verb()));
        assert!(text.len() <= 1024);
    }
}

#[test]
fn what_is_not_exactly_a_request_is_refused() {
    let snap = snap_fields(259);
    let upper = FS.to_uppercase();
    let bad = [
        String::new(),
        "binspect".to_owned(),
        format!("binspect top={TOP}"),
        format!("binspect subvolume=@home top={TOP}"),
        format!("binspect top={TOP} fs={FS} subvolume="),
        format!("binspect top={TOP} fs={FS} subvolume=/"),
        format!("binspect top={TOP} fs={FS} subvolume=@home/.."),
        format!("binspect top={TOP} fs={FS} subvolume=.sysdeck-backup"),
        format!("binspect top={TOP} fs={FS} subvolume=@ho me"),
        format!("binspect top={TOP} fs={FS} subvolume=@home extra=1"),
        format!("binspect  top={TOP} subvolume=@home"),
        format!("binspect top={TOP} fs={FS} subvolume=@home "),
        "binspect top=relative fs=d850e6f5-459f-44da-b3be-9a0168fd2c10 subvolume=@home".to_owned(),
        "binspect top=/a/../b fs=d850e6f5-459f-44da-b3be-9a0168fd2c10 subvolume=@home".to_owned(),
        format!("bcreate top={TOP} fs={upper} subvolume=@home id=256 uuid={HOME} name={NAME}"),
        format!("bcreate top={TOP} fs={FS} subvolume=@home id=0256 uuid={HOME} name={NAME}"),
        format!("bcreate top={TOP} fs={FS} subvolume=@home id=256 uuid=- name={NAME}"),
        format!("bcreate top={TOP} fs={FS} subvolume=@home id=256 uuid={HOME} name=daily"),
        format!(
            "bcreate top={TOP} fs={FS} subvolume=@home id=256 uuid={HOME} name={NAME} read_only=0"
        ),
        format!("bdestroy {snap}"),
        format!("bdestroy {snap} top={TOP} recursive=1"),
        format!("bdestroy {} top={TOP}", snap.replace("id=259", "id=-1")),
        format!(
            "bdestroy {} top={TOP}",
            snap.replace(&format!("parent={HOME}"), "parent=-")
        ),
        format!(
            "bdestroy {} top={TOP}",
            snap.replace(&format!("uuid={SNAPU}"), "uuid=x")
        ),
        format!("bours fs={FS} top={TOP}"),
        format!("bours top={TOP} fs=nope"),
        format!("bmounttop fs={FS} at=/"),
        format!("bmounttop fs={FS} at=-o"),
        format!("bmounttop fs={FS} at={TOP} options=rw"),
        format!("bmountsnap {snap} top={TOP}"),
        format!("bmountsnap {snap} at={AT} top={TOP}"),
        format!("bmountsnap {snap} top={TOP} at={AT} subvolid=5"),
        "bunmount at=/a b".to_owned(),
        "bunmount at=".to_owned(),
        "bmounted dir=relative".to_owned(),
        "bmounted at=/run/x".to_owned(),
        "btrfs top=/x".to_owned(),
        "BINSPECT top=/x subvolume=@home".to_owned(),
        "zinspect dataset=tank/home".to_owned(),
        format!("inspect top={TOP}"),
    ];
    for text in &bad {
        assert!(BtrfsRequest::decode(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_place_that_is_not_plain_is_not_even_written() {
    for bad in ["relative", "/a b", "/a/../b", "/a\n", "/a@b"] {
        assert!(
            BtrfsRequest::Unmount(path(bad)).encode().is_err(),
            "{bad:?}"
        );
        assert!(
            BtrfsRequest::Mounted(path(bad)).encode().is_err(),
            "{bad:?}"
        );
        let request = BtrfsRequest::MountSnapshot {
            top: path(bad),
            snap: snap(1),
            at: at(),
        };
        assert!(request.encode().is_err(), "{bad:?}");
        let request = BtrfsRequest::MountSnapshot {
            top: top(),
            snap: snap(1),
            at: path(bad),
        };
        assert!(request.encode().is_err(), "{bad:?}");
    }
}

#[test]
fn the_longest_request_there_can_be_is_a_line() {
    let long = format!("/{}", "a".repeat(254));
    let request = BtrfsRequest::MountSnapshot {
        top: path(&long),
        snap: snap(u64::MAX),
        at: path(&long),
    };
    let line = request.encode().unwrap();
    assert!(line.len() <= 1024, "{}", line.len());
    assert_eq!(BtrfsRequest::decode(line.trim_end()).unwrap(), request);
    let too_long = format!("/{}", "a".repeat(255));
    let request = BtrfsRequest::Unmount(path(&too_long));
    assert!(
        request.encode().is_err(),
        "a place that is too long is not written"
    );
    assert!(
        BtrfsRequest::decode(&format!("bunmount at={too_long}")).is_err(),
        "nor read"
    );
}
