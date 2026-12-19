#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Read;
use std::time::Duration;

use common::*;
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{
    Class, MAX_LINE, MAX_REPLY, MAX_ROW, Request, SocketRunner, WireError, reply, serve,
};

#[test]
fn every_kind_of_failure_reads_back_as_itself_by_every_decoder() {
    for (text, why) in [
        ("ERR failed\n", RunnerError::Failed),
        ("ERR gone\n", RunnerError::Gone),
        ("ERR busy\n", RunnerError::Busy),
        ("ERR timedout\n", RunnerError::TimedOut),
    ] {
        assert_eq!(reply::decode_unit(text), Ok(Err(why)));
        assert_eq!(reply::decode_inspection(text), Ok(Err(why)));
        assert_eq!(reply::decode_snap(text), Ok(Err(why)));
        assert_eq!(reply::decode_usage(text), Ok(Err(why)));
        assert_eq!(reply::decode_list(text), Ok(Err(why)));
        assert_eq!(reply::decode_found(text), Ok(Err(why)));
        assert_eq!(reply::error(why), text);
    }
}

#[test]
fn an_inspection_reads_back_with_each_file_system_layer_and_pool() {
    for (fs, layer, pool) in [
        (FsKind::Ext4, Layer::Classic, None),
        (FsKind::Xfs, Layer::Classic, None),
        (
            FsKind::Ext4,
            Layer::Thin,
            Some(PoolUse {
                data: Tenths::new(0).unwrap(),
                meta: Tenths::new(1000).unwrap(),
            }),
        ),
        (
            FsKind::Xfs,
            Layer::Thin,
            Some(PoolUse {
                data: Tenths::new(454).unwrap(),
                meta: Tenths::new(108).unwrap(),
            }),
        ),
    ] {
        let found = Inspection {
            at: pin(),
            bytes: 5,
            fs,
            layer,
            vg_free: 6,
            pool,
        };
        let text = reply::inspection(&found);
        assert_eq!(reply::decode_inspection(&text), Ok(Ok(found)), "{text}");
    }
}

#[test]
fn the_other_replies_read_back_as_they_were_written() {
    assert_eq!(reply::decode_unit(&reply::unit()), Ok(Ok(())));
    assert_eq!(
        reply::decode_snap(&reply::snap(&snap_ref())),
        Ok(Ok(snap_ref()))
    );
    for now in [
        Usage::Classic {
            used: Tenths::new(0).unwrap(),
            invalid: false,
        },
        Usage::Classic {
            used: Tenths::new(1000).unwrap(),
            invalid: true,
        },
        Usage::Thin(PoolUse {
            data: Tenths::new(921).unwrap(),
            meta: Tenths::new(7).unwrap(),
        }),
    ] {
        assert_eq!(reply::decode_usage(&reply::usage(&now)), Ok(Ok(now)));
    }
    let item = Seen {
        vg: name("vg0"),
        lv: name("x"),
        uuid: uuid(3),
        tagged: true,
        mounted_at: Some(path("/run/x")),
    };
    assert_eq!(
        reply::decode_found(&reply::found(Some(&item))),
        Ok(Ok(Some(item.clone())))
    );
    assert_eq!(reply::decode_found(&reply::found(None)), Ok(Ok(None)));
    assert_eq!(
        reply::decode_list(&reply::list(&[item.clone(), item.clone()])),
        Ok(Ok(vec![item.clone(), item]))
    );
    assert_eq!(reply::decode_list(&reply::list(&[])), Ok(Ok(vec![])));
}

fn longest_row(n: u64) -> String {
    let vg = "a".repeat(128);
    let lv = "b".repeat(128);
    let mount = format!("/{}", "c".repeat(254));
    format!(
        "SEEN vg={vg} lv={lv} uuid={} tagged=1 mount={mount}\n",
        uuid(n)
    )
}

#[test]
fn the_longest_reply_there_can_be_is_exactly_the_cap_and_is_taken() {
    let row = longest_row(1);
    assert_eq!(
        row.len(),
        MAX_ROW,
        "the longest row has the length the cap was worked out from"
    );
    let text = format!("OK count={}\n{}", MAX_SEEN + 1, row.repeat(MAX_SEEN + 1));
    assert_eq!(text.len(), MAX_REPLY);
    let mut runner = SocketRunner::new(
        Script {
            reply: text.clone().into_bytes(),
            hang: false,
        },
        Duration::from_secs(30),
    );
    assert_eq!(runner.list().unwrap().len(), MAX_SEEN + 1);
    let mut over = text.into_bytes();
    over.push(b'\n');
    let mut runner = SocketRunner::new(
        Script {
            reply: over,
            hang: false,
        },
        Duration::from_secs(30),
    );
    assert_eq!(
        runner.list(),
        Err(RunnerError::Failed),
        "one byte over the cap"
    );
}

#[test]
fn a_flood_of_a_request_is_not_read_past_what_could_be_a_line() {
    struct Endless(usize);
    impl Read for Endless {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            buf.fill(b'a');
            self.0 += buf.len();
            Ok(buf.len())
        }
    }
    let mut endless = Endless(0);
    let (mut out, mut spy) = (Vec::new(), Spy::new(Layer::Classic));
    let served = serve(Class::Snapshot, &mut endless, &mut out, &mut spy).unwrap();
    assert_eq!(
        served,
        sysdeck_backup_wire::Served::Refused(WireError::TooLong)
    );
    assert_eq!(
        endless.0,
        MAX_LINE + 2,
        "bytes taken from a stream that does not end: a line, its end, and one to know it is over"
    );
}

#[test]
fn the_errors_say_something_and_say_different_things() {
    let all = [
        WireError::Malformed("a rule"),
        WireError::TooLong,
        WireError::Trailing,
        WireError::NotForThisClass,
    ];
    let texts: Vec<String> = all.iter().map(ToString::to_string).collect();
    assert_eq!(texts[0], "a rule");
    assert!(texts.iter().all(|t| !t.is_empty()));
    let mut unique = texts.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len());
    let _ = Request::List;
}
