#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::*;
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{MAX_REPLY, SocketRunner};

fn says(reply: &str) -> SocketRunner<Script> {
    SocketRunner::new(
        Script {
            reply: reply.as_bytes().to_vec(),
            hang: false,
        },
        Duration::from_secs(5),
    )
}

fn bytes(reply: &[u8]) -> SocketRunner<Script> {
    SocketRunner::new(
        Script {
            reply: reply.to_vec(),
            hang: false,
        },
        Duration::from_secs(5),
    )
}

fn inspection_reply() -> String {
    format!(
        "OK vg=vg0 lv=data uuid={} bytes=7 fs=xfs layer=classic vg_free=9 data=- meta=-\n",
        uuid(1)
    )
}

#[test]
fn a_good_reply_is_taken_and_a_failure_keeps_its_kind() {
    let found = says(&inspection_reply()).inspect(&pin()).unwrap();
    assert_eq!(
        (
            found.bytes,
            found.vg_free,
            found.fs,
            found.layer,
            found.pool
        ),
        (7, 9, FsKind::Xfs, Layer::Classic, None)
    );
    for (text, why) in [
        ("ERR failed\n", RunnerError::Failed),
        ("ERR gone\n", RunnerError::Gone),
        ("ERR busy\n", RunnerError::Busy),
        ("ERR timedout\n", RunnerError::TimedOut),
    ] {
        assert_eq!(says(text).inspect(&pin()), Err(why), "{text}");
        assert_eq!(says(text).remove(&snap_ref()), Err(why));
    }
}

#[test]
fn a_reply_that_is_not_exactly_what_was_asked_for_is_a_failure() {
    let good = inspection_reply();
    let bad = [
        "".to_owned(),
        "\n".into(),
        "OK".into(),
        good.trim_end().to_owned(),
        format!("{good}{good}"),
        format!("{good}\n"),
        good.replace("OK ", "ok "),
        good.replace("bytes=7", "bytes=-7"),
        good.replace("bytes=7", "bytes=07"),
        good.replace("fs=xfs", "fs=btrfs"),
        good.replace("layer=classic", "layer=thick"),
        good.replace("data=-", "data=5"),
        good.replace("data=- meta=-", "data=2000 meta=1"),
        good.replace(" meta=-", ""),
        good.replace("vg=vg0 lv=data", "lv=data vg=vg0"),
        format!("{} extra=1\n", good.trim_end()),
        "ERR\n".into(),
        "ERR whatever\n".into(),
        "ERR failed\nERR failed\n".into(),
        "ERR failed extra\n".into(),
        "ERR busy\nsomething\n".into(),
        "OK\n".into(),
        "<html>".into(),
    ];
    for text in bad {
        assert_eq!(
            says(&text).inspect(&pin()),
            Err(RunnerError::Failed),
            "{text:?}"
        );
    }
    assert_eq!(
        bytes(&[0xff, 0xfe, b'\n']).inspect(&pin()),
        Err(RunnerError::Failed)
    );
}

#[test]
fn a_unit_reply_has_no_fields_and_no_body() {
    assert_eq!(says("OK\n").remove(&snap_ref()), Ok(()));
    for text in ["OK a=1\n", "OK\nSEEN\n", "OK\n\n", "OK \n", "OK", " OK\n"] {
        assert_eq!(
            says(text).remove(&snap_ref()),
            Err(RunnerError::Failed),
            "{text:?}"
        );
    }
}

#[test]
fn a_class_that_answers_with_another_volume_than_the_one_named_is_not_believed() {
    let other = "sysdeck-bak-20270115T080000Z-00000000000000cd";
    let made = |name: &str, vg: &str| format!("OK vg={vg} name={name} uuid={}\n", uuid(9));
    assert_eq!(
        says(&made(SNAP, "vg0"))
            .create(&plan(Some(1)))
            .unwrap()
            .uuid,
        uuid(9)
    );
    assert_eq!(
        says(&made(other, "vg0")).create(&plan(Some(1))),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        says(&made(SNAP, "vg1")).create(&plan(Some(1))),
        Err(RunnerError::Failed)
    );
    let row = |vg: &str, lv: &str| {
        format!(
            "OK found=1\nSEEN vg={vg} lv={lv} uuid={} tagged=1 mount=-\n",
            uuid(3)
        )
    };
    let (vg, lv) = (name("vg0"), name("data"));
    assert!(says(&row("vg0", "data")).find(&vg, &lv).unwrap().is_some());
    assert_eq!(
        says(&row("vg0", "other")).find(&vg, &lv),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        says(&row("vg1", "data")).find(&vg, &lv),
        Err(RunnerError::Failed)
    );
    assert_eq!(says("OK found=0\n").find(&vg, &lv), Ok(None));
}

#[test]
fn a_list_has_as_many_rows_as_it_says_and_not_more_than_the_bound() {
    let row = |n: u64| format!("SEEN vg=vg0 lv=s{n} uuid={} tagged=0 mount=-\n", uuid(n));
    let list = |count: usize, rows: usize| {
        format!(
            "OK count={count}\n{}",
            (0..rows as u64).map(row).collect::<String>()
        )
    };
    assert_eq!(says(&list(3, 3)).list().unwrap().len(), 3);
    assert_eq!(says(&list(0, 0)).list().unwrap().len(), 0);
    assert_eq!(says(&list(3, 2)).list(), Err(RunnerError::Failed));
    assert_eq!(says(&list(2, 3)).list(), Err(RunnerError::Failed));
    assert_eq!(
        says(&list(MAX_SEEN + 1, MAX_SEEN + 1))
            .list()
            .unwrap()
            .len(),
        MAX_SEEN + 1
    );
    assert_eq!(
        says(&list(MAX_SEEN + 2, MAX_SEEN + 2)).list(),
        Err(RunnerError::Failed)
    );
    assert_eq!(says("OK count=-1\n").list(), Err(RunnerError::Failed));
    assert_eq!(
        says("OK count=1\nnot a row\n").list(),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        says("OK count=1\nSEEN vg=vg0 lv=x uuid=1 tagged=1 mount=-\n").list(),
        Err(RunnerError::Failed)
    );
}

#[test]
fn a_mount_point_is_a_plain_path_or_the_mark_of_one_that_is_not() {
    let list = |mount: &str| {
        says(&format!(
            "OK count=1\nSEEN vg=vg0 lv=x uuid={} tagged=1 mount={mount}\n",
            uuid(1)
        ))
        .list()
    };
    assert_eq!(list("-").unwrap()[0].mounted_at, None);
    assert_eq!(list("/run/x").unwrap()[0].mounted_at, Some(path("/run/x")));
    assert_eq!(list("~").unwrap()[0].mounted_at, Some(path("/?")));
    for bad in ["/a b", "x", "/a/../b", "?", "", "/?"] {
        assert_eq!(list(bad), Err(RunnerError::Failed), "{bad:?}");
    }
}

#[test]
fn a_reply_without_end_is_cut_at_the_cap_and_does_not_fill_memory() {
    let flood = vec![b'a'; MAX_REPLY + 4096];
    assert_eq!(bytes(&flood).inspect(&pin()), Err(RunnerError::Failed));
    let mut at_cap = inspection_reply().into_bytes();
    at_cap.resize(MAX_REPLY, b' ');
    assert_eq!(
        bytes(&at_cap).inspect(&pin()),
        Err(RunnerError::Failed),
        "the cap is not a licence for padding"
    );
}

#[test]
fn a_class_that_does_not_answer_is_a_timeout_and_not_a_wait_for_ever() {
    let mut runner = SocketRunner::new(
        Script {
            reply: vec![],
            hang: true,
        },
        Duration::from_millis(400),
    );
    let started = Instant::now();
    assert_eq!(runner.inspect(&pin()), Err(RunnerError::TimedOut));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_class_that_closes_without_a_word_is_a_failure() {
    assert_eq!(bytes(b"").list(), Err(RunnerError::Failed));
}

#[test]
fn what_cannot_be_said_is_not_sent_and_no_connection_is_made() {
    let pairs = Pairs::new(Layer::Classic);
    let opened = std::sync::Arc::clone(&pairs.opened);
    let mut runner = SocketRunner::new(pairs, Duration::from_secs(5));
    assert_eq!(
        runner.mount(&snap_ref(), &path("/run/x"), "ro,rw,suid"),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        runner.mount(&snap_ref(), &path("/run/a b"), mount_options(FsKind::Xfs)),
        Err(RunnerError::Failed)
    );
    assert_eq!(runner.unmount(&path("relative")), Err(RunnerError::Failed));
    assert!(
        opened.lock().unwrap().is_empty(),
        "{:?}",
        opened.lock().unwrap()
    );
}

#[test]
fn the_call_that_makes_a_snapshot_may_wait_less_than_the_others_and_only_that_one() {
    let hanging = || Script {
        reply: vec![],
        hang: true,
    };
    let mut runner = SocketRunner::new(hanging(), Duration::from_secs(3))
        .with_create_wait(Duration::from_millis(300));
    let started = Instant::now();
    assert_eq!(
        runner.create(&plan(Some(1 << 30))),
        Err(RunnerError::TimedOut)
    );
    assert!(
        started.elapsed() < Duration::from_millis(1_500),
        "{:?}",
        started.elapsed()
    );

    // The others keep the wait of the runner: this one is still waiting when the create has long gone.
    let started = Instant::now();
    assert_eq!(runner.inspect(&pin()), Err(RunnerError::TimedOut));
    assert!(
        started.elapsed() >= Duration::from_millis(2_500),
        "{:?}",
        started.elapsed()
    );
}
