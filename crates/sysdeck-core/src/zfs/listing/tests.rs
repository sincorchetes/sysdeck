use super::*;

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
        }],
        snapshots: vec![Snapshot {
            name: "tank/home@a".into(),
            used: 1,
            guid: "9".into(),
        }],
    }
}

fn lines(listing: &Listing) -> Vec<String> {
    let mut all: Vec<String> = listing.pools.iter().map(Pool::line).collect();
    all.extend(listing.datasets.iter().map(Dataset::line));
    all.extend(listing.snapshots.iter().map(Snapshot::line));
    all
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
        "dataset\ttank//a\t1\t1\t/a\t7",
        "dataset\ttank/a\t-1\t1\t/a\t7",
        "snapshot\ttank/a\t1\t7",
        "snapshot\ttank/a@b/c\t1\t7",
        "volume\ttank\t1",
        "",
    ];
    assert_eq!(Listing::parse(&bad), Listing::default());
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
        .map(|n| format!("dataset\ttank/d{n}\t1\t1\t/x\t{}", n + 1))
        .collect();
    assert_eq!(Listing::parse(&many).datasets.len(), MAX_ENTRIES);
    let mixed: Vec<String> = many
        .iter()
        .take(MAX_ENTRIES)
        .cloned()
        .chain(["snapshot\ttank/a@b\t1\t5".to_owned()])
        .collect();
    assert!(
        Listing::parse(&mixed).snapshots.is_empty(),
        "datasets and snapshots share the bound"
    );
}
