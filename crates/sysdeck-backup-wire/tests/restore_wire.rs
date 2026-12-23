#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod restore_support;

use restore_support::{line, request};
use sysdeck_backup_wire::{
    RestoreCounts, RestoreFailure, RestoreRequest, decode_reply, encode_reply,
};

#[test]
fn a_request_reads_back_as_it_was_written_and_the_top_is_a_slash() {
    let first = request();
    assert_eq!(
        first.encode(),
        format!(
            "restore run=00000000000000ab snapshot={} id={} uid=1000 gid=100 path=/home/alice/docs\n",
            "a".repeat(64),
            "0123456789abcdef".repeat(4)
        )
    );
    assert_eq!(RestoreRequest::decode(&line(&first)).unwrap(), first);
    let top = RestoreRequest {
        path: "/".to_owned(),
        ..request()
    };
    assert_eq!(RestoreRequest::decode(&line(&top)).unwrap(), top);
}

#[test]
fn anything_that_is_not_exactly_a_request_is_refused() {
    let good = line(&request());
    let with = |from: &str, to: &str| good.replacen(from, to, 1);
    let upper = "A".repeat(64);
    for bad in [
        with("restore", "capture"),
        with("run=00000000000000ab", "run=AB"),
        with(&"a".repeat(64), &upper),
        with(&"a".repeat(64), &"a".repeat(63)),
        with("uid=1000", "uid=01000"),
        with("uid=1000", "uid=-1"),
        with("uid=1000", "uid=4294967296"),
        with("gid=100", "gid=x"),
        with("path=/home/alice/docs", "path=home/alice"),
        with("path=/home/alice/docs", "path=/home/../etc"),
        with("path=/home/alice/docs", "path=/home//alice"),
        with("path=/home/alice/docs", "path=/home/a b"),
        with("path=/home/alice/docs", "path=/home/alice/docs/"),
        with(
            "path=/home/alice/docs",
            &format!("path=/{}", "d".repeat(1100)),
        ),
        format!("{good} extra=1"),
        good.replace(" uid=1000 gid=100", " gid=100 uid=1000"),
        good.replace(" gid=100", ""),
        format!("{good}  "),
    ] {
        assert!(RestoreRequest::decode(&bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_reply_has_counts_in_a_fixed_order_or_a_word_of_a_closed_list() {
    let counts = RestoreCounts {
        folders: 1,
        files: 2,
        bytes: 3,
        links: 4,
        links_skipped: 5,
        specials_skipped: 6,
        special_bits_cleared: 7,
        world_write_cleared: 8,
        xattrs_dropped: 9,
        names_refused: 10,
    };
    let text = encode_reply(&Ok(counts));
    assert_eq!(
        text,
        "OK folders=1 files=2 bytes=3 links=4 links_skipped=5 specials_skipped=6 bits_cleared=7 wwrite_cleared=8 xattrs_dropped=9 names_refused=10\n"
    );
    assert_eq!(decode_reply(text.trim_end()).unwrap(), Ok(counts));
    for why in [
        RestoreFailure::Refused,
        RestoreFailure::Changed,
        RestoreFailure::Limit,
        RestoreFailure::NoSpace,
        RestoreFailure::Busy,
        RestoreFailure::Failed,
    ] {
        let said = encode_reply(&Err(why));
        assert_eq!(decode_reply(said.trim_end()).unwrap(), Err(why), "{said}");
    }
    for bad in [
        "ERR nothing",
        "ERR",
        "OK",
        "OK folders=1",
        "NO files=1",
        "OK files=1 folders=1",
    ] {
        assert!(decode_reply(bad).is_err(), "{bad:?}");
    }
}
