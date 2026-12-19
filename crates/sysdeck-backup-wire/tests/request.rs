#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{Request, WireError};

fn all() -> Vec<Request> {
    vec![
        Request::Inspect(pin()),
        Request::Create(plan(Some(33_554_432))),
        Request::Create(plan(None)),
        Request::Create(plan(Some(0))),
        Request::Activate(snap_ref()),
        Request::Mount {
            snap: snap_ref(),
            fs: FsKind::Xfs,
            at: path("/run/sysdeck-backup-mnt/00000000000000ab"),
        },
        Request::Mount {
            snap: snap_ref(),
            fs: FsKind::Ext4,
            at: path("/run/x"),
        },
        Request::Usage(snap_ref()),
        Request::Unmount(path("/run/sysdeck-backup-mnt/00000000000000ab")),
        Request::Remove(snap_ref()),
        Request::List,
        Request::Find {
            vg: name("vg0"),
            lv: name("a-b.c_d+e"),
        },
    ]
}

fn decode(line: &str) -> Result<Request, WireError> {
    Request::decode(line)
}

#[test]
fn every_request_is_one_line_that_reads_back_as_itself() {
    for request in all() {
        let line = request.encode().unwrap();
        assert!(
            line.ends_with('\n') && line.matches('\n').count() == 1,
            "{line:?}"
        );
        assert_eq!(
            decode(line.trim_end_matches('\n')).unwrap(),
            request,
            "{line}"
        );
    }
}

#[test]
fn the_lines_are_what_the_record_says_they_are() {
    let lines: Vec<String> = all().iter().map(|r| r.encode().unwrap()).collect();
    assert_eq!(
        lines[0],
        format!("inspect vg=vg0 lv=data uuid={}\n", uuid(1))
    );
    assert_eq!(
        lines[1],
        format!(
            "create vg=vg0 lv=data uuid={} name={SNAP} size=33554432\n",
            uuid(1)
        )
    );
    assert_eq!(
        lines[2],
        format!(
            "create vg=vg0 lv=data uuid={} name={SNAP} size=-\n",
            uuid(1)
        )
    );
    assert_eq!(
        lines[5],
        format!(
            "mount vg=vg0 name={SNAP} uuid={} fs=xfs at=/run/sysdeck-backup-mnt/00000000000000ab\n",
            uuid(7)
        )
    );
    assert_eq!(lines[10], "list\n");
}

#[test]
fn the_verbs_are_the_names_of_the_calls() {
    let verbs: Vec<_> = all().iter().map(Request::verb).collect();
    assert_eq!(
        verbs,
        [
            "inspect", "create", "create", "create", "activate", "mount", "mount", "usage",
            "unmount", "remove", "list", "find"
        ]
    );
}

fn good(verb: &str) -> String {
    all()
        .iter()
        .find(|r| r.verb() == verb)
        .unwrap()
        .encode()
        .unwrap()
        .trim_end()
        .to_owned()
}

#[test]
fn a_line_that_is_not_exactly_the_shape_of_its_verb_is_refused() {
    let inspect = good("inspect");
    let u = uuid(1).to_string();
    let bad = [
        String::new(),
        " ".into(),
        format!(" {inspect}"),
        format!("{inspect} "),
        inspect.replace(' ', "  "),
        inspect.replace(' ', "\t"),
        format!("{inspect} extra=1"),
        format!("{inspect} vg=vg0"),
        format!("inspect lv=data vg=vg0 uuid={u}"),
        format!("inspect vg=vg0 uuid={u}"),
        format!("inspect vg=vg0 lv=data uuid={u} uuid={u}"),
        format!("inspect vg= lv=data uuid={u}"),
        "inspect vg=vg0 lv=data uuid".to_owned(),
        format!("inspect vg=vg0 lv=data uuid={u}={u}"),
        format!("INSPECT vg=vg0 lv=data uuid={u}"),
        format!("inspect VG=vg0 lv=data uuid={u}"),
        format!("inspect vg=-vg lv=data uuid={u}"),
        format!("inspect vg=v/g lv=data uuid={u}"),
        format!("inspect vg=vg0 lv=data uuid={}", &u[1..]),
        "frobnicate vg=vg0".into(),
        "list now".into(),
        "list x=1".into(),
        format!("{inspect}\n"),
        format!("{inspect}\0"),
        "inspect vg=vg\u{e9}0 lv=data uuid=0".into(),
        "x".repeat(2000),
    ];
    for line in bad {
        assert!(decode(&line).is_err(), "{line:?}");
    }
}

#[test]
fn numbers_and_flags_have_one_spelling() {
    let create = |size: &str| {
        format!(
            "create vg=vg0 lv=data uuid={} name={SNAP} size={size}",
            uuid(1)
        )
    };
    for ok in ["0", "7", "18446744073709551615"] {
        assert!(decode(&create(ok)).is_ok(), "{ok}");
    }
    for bad in [
        "",
        "007",
        "+7",
        "-7",
        "1e3",
        "0x10",
        "7 ",
        "1.5",
        "18446744073709551616",
        "99999999999999999999999",
    ] {
        assert!(decode(&create(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn a_snapshot_name_is_ours_or_it_is_refused() {
    let line = |name: &str| format!("activate vg=vg0 name={name} uuid={}", uuid(7));
    assert!(decode(&line(SNAP)).is_ok());
    for bad in [
        "data",
        "sysdeck-bak-mine",
        "sysdeck-bak-20270115T080000Z-00000000000000AB",
        &SNAP[..SNAP.len() - 1],
    ] {
        assert!(decode(&line(bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_mount_point_is_a_plain_absolute_path_and_nothing_else() {
    let line = |at: &str| format!("unmount at={at}");
    for ok in [
        "/run/x",
        "/a",
        "/run/sysdeck-backup-mnt/00000000000000ab",
        "/a_b.c+d-e/f",
    ] {
        assert!(decode(&line(ok)).is_ok(), "{ok}");
    }
    let long = format!("/{}", "a".repeat(255));
    for bad in [
        "run/x",
        "/",
        "//x",
        "/a//b",
        "/a/",
        "/a/./b",
        "/a/../b",
        "/..",
        "/a b",
        "/a;b",
        "/a\\b",
        "/a$b",
        "/\u{e9}",
        long.as_str(),
    ] {
        assert!(decode(&line(bad)).is_err(), "{bad:?}");
    }
    assert!(decode(&line(&format!("/{}", "a".repeat(254)))).is_ok());
}

#[test]
fn the_options_of_a_mount_never_cross_only_the_file_system_does() {
    let mount = |fs: &str| {
        format!(
            "mount vg=vg0 name={SNAP} uuid={} fs={fs} at=/run/x",
            uuid(7)
        )
    };
    assert!(decode(&mount("xfs")).is_ok() && decode(&mount("ext4")).is_ok());
    for bad in ["btrfs", "XFS", "ro,nouuid", "xfs,rw", ""] {
        assert!(decode(&mount(bad)).is_err(), "{bad:?}");
    }
    assert!(decode(&format!("{} options=rw", mount("xfs"))).is_err());
}

#[test]
fn a_path_that_is_not_plain_is_not_written_at_all() {
    for odd in ["relative", "/a b", "/a/../b", "/"] {
        let request = Request::Unmount(path(odd));
        assert!(request.encode().is_err(), "{odd}");
    }
}

#[test]
fn what_decodes_encodes_to_the_same_line_whatever_was_done_to_it() {
    // Mutations of good lines with a small generator: whatever still decodes must be canonical.
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let alphabet = b" =-_/.0123456789abcdefxyzOKSEN\n\t,:~?";
    let lines: Vec<String> = all()
        .iter()
        .map(|r| r.encode().unwrap().trim_end().to_owned())
        .collect();
    let mut decoded = 0;
    for _ in 0..40_000 {
        let mut bytes = lines[(next() % lines.len() as u64) as usize]
            .clone()
            .into_bytes();
        for _ in 0..=(next() % 3) {
            let at = (next() % (bytes.len() as u64 + 1)) as usize;
            match next() % 3 {
                0 if at < bytes.len() => {
                    bytes.remove(at);
                }
                1 => bytes.insert(at, alphabet[(next() % alphabet.len() as u64) as usize]),
                _ if at < bytes.len() => {
                    bytes[at] = alphabet[(next() % alphabet.len() as u64) as usize]
                }
                _ => {}
            }
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        if let Ok(request) = decode(&text) {
            decoded += 1;
            assert_eq!(request.encode().unwrap().trim_end(), text, "{text:?}");
        }
    }
    assert!(
        decoded > 100,
        "the generator found almost no good line ({decoded})"
    );
}
