#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{Class, MAX_LINE, Request, Served, WireError, serve};

fn feed(class: Class, input: &[u8]) -> (Served, String, Spy) {
    let (mut spy, mut out) = (Spy::new(Layer::Classic), Vec::new());
    let served = serve(class, input, &mut out, &mut spy).unwrap();
    (served, String::from_utf8(out).unwrap(), spy)
}

fn line(request: &Request) -> Vec<u8> {
    request.encode().unwrap().into_bytes()
}

#[test]
fn a_good_request_is_done_by_the_runner_and_answered() {
    let (served, reply, spy) = feed(Class::Snapshot, &line(&Request::Inspect(pin())));
    assert_eq!(served, Served::Done("inspect"));
    assert!(reply.starts_with("OK vg=vg0 lv=data uuid="), "{reply}");
    assert_eq!(spy.inner.calls, [Step::Inspect]);
}

#[test]
fn a_failure_of_the_runner_is_its_kind_and_nothing_more() {
    for (why, text) in [
        (RunnerError::Failed, "ERR failed\n"),
        (RunnerError::Gone, "ERR gone\n"),
        (RunnerError::Busy, "ERR busy\n"),
        (RunnerError::TimedOut, "ERR timedout\n"),
    ] {
        let (mut spy, mut out) = (Spy::new(Layer::Classic), Vec::new());
        spy.inner.fail(Step::Inspect, why);
        let served = serve(
            Class::Snapshot,
            &line(&Request::Inspect(pin()))[..],
            &mut out,
            &mut spy,
        )
        .unwrap();
        assert_eq!(served, Served::Done("inspect"));
        assert_eq!(String::from_utf8(out).unwrap(), text);
    }
}

#[test]
fn what_is_not_exactly_one_good_line_is_refused_and_the_runner_is_not_called() {
    let good = line(&Request::List);
    let mut two = good.clone();
    two.extend_from_slice(&good);
    let cases: Vec<(&str, Vec<u8>, WireError)> = vec![
        ("nothing", vec![], WireError::Trailing),
        ("no end of line", b"list".to_vec(), WireError::Trailing),
        ("two lines", two, WireError::Trailing),
        (
            "bytes after the line",
            b"list\nx".to_vec(),
            WireError::Trailing,
        ),
        (
            "an empty line after",
            b"list\n\n".to_vec(),
            WireError::Trailing,
        ),
        (
            "a carriage return",
            b"list\r\n".to_vec(),
            WireError::Malformed("a line starts with a verb"),
        ),
        (
            "not text",
            vec![0xff, 0xfe, b'\n'],
            WireError::Malformed("text"),
        ),
        (
            "too long",
            [vec![b'a'; MAX_LINE + 1], b"\n".to_vec()].concat(),
            WireError::TooLong,
        ),
        ("a flood", vec![b'a'; 1 << 20], WireError::TooLong),
        (
            "a verb that is not one",
            b"nope\n".to_vec(),
            WireError::Malformed("a verb of the protocol"),
        ),
    ];
    for (what, input, why) in cases {
        let (served, reply, spy) = feed(Class::Snapshot, &input);
        assert_eq!(served, Served::Refused(why), "{what}");
        assert_eq!(reply, "ERR failed\n", "{what}");
        assert!(spy.inner.calls.is_empty(), "{what}: the runner was called");
    }
}

#[test]
fn the_longest_line_that_is_allowed_is_read_and_one_more_byte_is_not() {
    let pad = |n: usize| format!("find vg={} lv=x\n", "a".repeat(n)).into_bytes();
    // A name of 128 is the longest there is; the cap on the line is above any good request.
    assert!(matches!(
        feed(Class::Snapshot, &pad(128)).0,
        Served::Done("find")
    ));
    let at_cap = vec![b'x'; MAX_LINE];
    let mut line_at_cap = at_cap.clone();
    line_at_cap.push(b'\n');
    // At the cap it is read whole and then judged: a line of x is not a verb.
    assert_eq!(
        feed(Class::Snapshot, &line_at_cap).0,
        Served::Refused(WireError::Malformed("a line starts with a verb"))
    );
    let mut over = vec![b'x'; MAX_LINE + 1];
    over.push(b'\n');
    assert_eq!(
        feed(Class::Snapshot, &over).0,
        Served::Refused(WireError::TooLong)
    );
}

#[test]
fn a_class_serves_the_verbs_of_its_job_and_no_others() {
    let mount = Request::Mount {
        snap: snap_ref(),
        fs: FsKind::Xfs,
        at: path("/run/x"),
    };
    let requests = [
        Request::Inspect(pin()),
        Request::Create(plan(Some(1))),
        Request::Activate(snap_ref()),
        mount.clone(),
        Request::Usage(snap_ref()),
        Request::Unmount(path("/run/x")),
        Request::Remove(snap_ref()),
        Request::List,
        Request::Find {
            vg: name("vg0"),
            lv: name("data"),
        },
    ];
    for request in &requests {
        let serves = Class::of(request);
        for class in [Class::Snapshot, Class::Mount] {
            let (served, reply, spy) = feed(class, &line(request));
            if class == serves {
                assert!(
                    matches!(served, Served::Done(_)),
                    "{} by {class:?}",
                    request.verb()
                );
            } else {
                assert_eq!(
                    served,
                    Served::Refused(WireError::NotForThisClass),
                    "{} by {class:?}",
                    request.verb()
                );
                assert_eq!(reply, "ERR failed\n");
                assert!(
                    spy.inner.calls.is_empty(),
                    "the runner of {class:?} was called for {}",
                    request.verb()
                );
            }
        }
    }
    assert_eq!(Class::of(&mount), Class::Mount);
    assert_eq!(Class::of(&Request::List), Class::Snapshot);
    assert_eq!(Class::parse("snapshot"), Some(Class::Snapshot));
    assert_eq!(Class::parse("mount"), Some(Class::Mount));
    assert_eq!(Class::parse("Mount"), None);
    assert_eq!(Class::parse(""), None);
}

#[test]
fn the_options_of_a_mount_are_the_servers_own_for_that_file_system() {
    for (fs, options) in [
        (FsKind::Xfs, mount_options(FsKind::Xfs)),
        (FsKind::Ext4, mount_options(FsKind::Ext4)),
    ] {
        let request = Request::Mount {
            snap: snap_ref(),
            fs,
            at: path("/run/x"),
        };
        let (served, _, spy) = feed(Class::Mount, &line(&request));
        assert_eq!(served, Served::Done("mount"));
        assert_eq!(spy.mounted_with, [options]);
        assert!(options.starts_with("ro,"), "{options}");
    }
}
