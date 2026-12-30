use super::*;
use crate::zfs::{MAX_ENTRIES, MAX_POOLS};

fn sample() -> Listing {
    Listing {
        pools: vec![Pool {
            name: "tank".into(),
            health: "ONLINE".into(),
            size: 100,
            allocated: 40,
            guid: "7".into(),
            scan: "scrub repaired 0B".into(),
        }],
        datasets: vec![Dataset {
            name: "tank/home".into(),
            used: 5,
            available: 60,
            mountpoint: "/home".into(),
            guid: "8".into(),
            encryption: "aes-256-gcm".into(),
            keystatus: "unavailable".into(),
            mounted: true,
        }],
        snapshots: vec![Snapshot {
            name: "tank/home@a".into(),
            used: 1,
            guid: "9".into(),
        }],
        left_out: 0,
    }
}

fn lines(listing: &Listing) -> Vec<String> {
    listing.lines()
}

#[test]
fn a_listing_is_written_and_read_back() {
    assert_eq!(Listing::parse(&lines(&sample())), sample());
}

#[test]
fn what_is_not_what_it_says_is_left_out() {
    let bad = [
        "pool\t-x\tONLINE\t1\t1\t7\t",
        "pool\ttank\tONLINE\tnope\t1\t7\t",
        "pool\ttank\tONLINE\t1\t1\tg\t",
        "pool\ttank\tONLINE\t1\t1\t7",
        "dataset\ttank//a\t1\t1\t/a\t7\toff\t-\tno",
        "dataset\ttank/a\t-1\t1\t/a\t7\toff\t-\tno",
        "dataset\ttank/a\t1\t1\t/a\t7",
        "snapshot\ttank/a\t1\t7",
        "snapshot\ttank/a@b/c\t1\t7",
        "volume\ttank\t1",
        "",
    ];
    let read = Listing::parse(&bad);
    assert_eq!(
        read,
        Listing {
            left_out: bad.len(),
            ..Listing::default()
        }
    );
}

#[test]
fn text_has_no_control_characters_and_is_cut() {
    let line = format!(
        "pool\ttank\tONLI\u{7}NE\t1\t1\t7\t{}",
        "s".repeat(MAX_TEXT + 50)
    );
    let pool = &Listing::parse(&[line]).pools[0];
    assert_eq!(pool.health, "ONLI NE");
    assert_eq!(pool.scan.len(), MAX_TEXT);
}

#[test]
fn what_is_read_is_bounded() {
    let pools: Vec<String> = (0..MAX_POOLS + 5)
        .map(|n| format!("pool\tp{n}\tONLINE\t1\t1\t{}\t", n + 1))
        .collect();
    assert_eq!(Listing::parse(&pools).pools.len(), MAX_POOLS);
    let many: Vec<String> = (0..MAX_ENTRIES + 5)
        .map(|n| format!("dataset\ttank/d{n}\t1\t1\t/x\t{}\toff\t-\tno", n + 1))
        .collect();
    assert_eq!(Listing::parse(&many).datasets.len(), MAX_ENTRIES);
    let mixed: Vec<String> = many
        .iter()
        .take(MAX_ENTRIES)
        .cloned()
        .chain(["snapshot\ttank/a@b\t1\t5".to_owned()])
        .collect();
    let read = Listing::parse(&mixed);
    assert_eq!(
        read.snapshots.len(),
        1,
        "datasets leave room for the snapshots"
    );
    assert_eq!(
        Listing::parse(&many).left_out,
        5,
        "what is left out is counted"
    );
}

#[test]
fn a_dataset_is_locked_when_it_is_encrypted_and_its_key_is_not_loaded() {
    let set = |encryption: &str, keystatus: &str| {
        let line = format!("dataset\ttank/a\t1\t1\t/a\t7\t{encryption}\t{keystatus}\tno");
        Listing::parse(&[line]).datasets.remove(0)
    };
    let locked = set("aes-256-gcm", "unavailable");
    assert!(locked.is_encrypted() && locked.is_locked());
    let open = set("aes-256-gcm", "available");
    assert!(open.is_encrypted() && !open.is_locked());
    for plain in [
        set("off", "-"),
        set("-", "-"),
        set("", ""),
        set("off", "unavailable"),
    ] {
        assert!(!plain.is_encrypted() && !plain.is_locked(), "{plain:?}");
    }
}

#[test]
fn the_snapshots_that_come_first_leave_room_for_the_datasets() {
    let mut lines: Vec<String> = (0..MAX_ENTRIES)
        .map(|n| format!("snapshot\ttank/a@s{n}\t1\t{}", n + 1))
        .collect();
    lines.push("dataset\ttank/late\t1\t1\t/x\t5\toff\t-\tno".into());
    let listing = Listing::parse(&lines);
    assert_eq!(
        (listing.snapshots.len(), listing.datasets.len()),
        (MAX_ENTRIES, 1)
    );
}

#[test]
fn a_dataset_is_mounted_only_when_zfs_says_yes() {
    let set = |mounted: &str| {
        let line = format!("dataset\ttank/a\t1\t1\t/a\t7\toff\t-\t{mounted}");
        Listing::parse(&[line]).datasets.remove(0).mounted
    };
    assert!(set("yes"));
    for other in ["no", "-", "", "YES"] {
        assert!(!set(other), "{other}");
    }
}

#[test]
fn what_the_runner_left_out_is_said_with_the_lines_and_read_back() {
    let mut listing = sample();
    assert!(!listing.lines().iter().any(|line| line.starts_with("left")));
    listing.left_out = 3;
    let mut written = listing.lines();
    assert_eq!(written.last().unwrap(), "left\t3");
    assert_eq!(Listing::parse(&written), listing);
    // A line the reader does not take is counted with what the runner left out.
    written.push("volume\ttank\t1".into());
    assert_eq!(Listing::parse(&written).left_out, 4);
}

#[test]
fn the_snapshots_have_a_most_of_their_own() {
    let many: Vec<String> = (0..=MAX_ENTRIES)
        .map(|n| format!("snapshot\ttank/a@s{n}\t1\t{}", n + 1))
        .collect();
    let read = Listing::parse(&many);
    assert_eq!((read.snapshots.len(), read.left_out), (MAX_ENTRIES, 1));
}
