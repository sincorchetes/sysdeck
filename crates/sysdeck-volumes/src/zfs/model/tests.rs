use super::*;
use crate::blocks::Block;

pub(crate) fn block(name: &str) -> Block {
    Block {
        path: format!("/org/freedesktop/UDisks2/block_devices/{name}"),
        device: format!("/dev/{name}"),
        size: 1 << 30,
        ..Block::default()
    }
}

pub(crate) fn pool(name: &str, scan: &str) -> Pool {
    Pool {
        name: name.into(),
        health: "ONLINE".into(),
        size: 100,
        allocated: 10,
        guid: "1".into(),
        scan: scan.into(),
    }
}

fn dataset(name: &str) -> Dataset {
    encrypted(name, "off", "-")
}

fn encrypted(name: &str, encryption: &str, keystatus: &str) -> Dataset {
    Dataset {
        name: name.into(),
        used: 1,
        available: 9,
        mountpoint: "none".into(),
        guid: "2".into(),
        encryption: encryption.into(),
        keystatus: keystatus.into(),
        mounted: false,
    }
}

fn taken(name: &str) -> Taken {
    Taken {
        name: name.into(),
        used: 0,
        guid: "3".into(),
    }
}

pub(crate) fn world() -> Snapshot {
    Snapshot {
        listing: Listing {
            pools: vec![
                pool("tank", "none requested"),
                pool("backup", "scrub in progress"),
            ],
            datasets: vec![
                encrypted("tank/home", "aes-256-gcm", "available"),
                dataset("backup"),
                dataset("tank"),
                encrypted("tank/home/me", "aes-256-gcm", "unavailable"),
            ],
            snapshots: vec![
                taken("tank/home/me@b"),
                taken("tank/home@a"),
                taken("gone/x@z"),
            ],
            left_out: 0,
        },
        blocks: Blocks(vec![block("sdc"), block("sdd")]),
    }
}

#[test]
fn each_pool_is_followed_by_its_datasets_by_name_and_their_snapshots() {
    assert_eq!(
        world().rows(),
        [
            Row::Pool(0),
            Row::Dataset(2),
            Row::Dataset(0),
            Row::Snapshot(1),
            Row::Dataset(3),
            Row::Snapshot(0),
            Row::Pool(1),
            Row::Dataset(1),
        ]
    );
}

#[test]
fn a_row_is_called_by_its_name_and_a_row_that_is_not_there_by_none() {
    let world = world();
    assert_eq!(world.key(Row::Pool(0)).as_deref(), Some("pool tank"));
    assert_eq!(
        world.key(Row::Dataset(2)).as_deref(),
        Some("dataset tank"),
        "not the pool's key"
    );
    assert_eq!(
        world.key(Row::Dataset(3)).as_deref(),
        Some("dataset tank/home/me")
    );
    assert_eq!(
        world.key(Row::Snapshot(1)).as_deref(),
        Some("snapshot tank/home@a")
    );
    assert!(
        [Row::Pool(9), Row::Dataset(9), Row::Snapshot(9)]
            .into_iter()
            .all(|r| world.key(r).is_none())
    );
}

#[test]
fn a_scrub_going_on_is_known() {
    let mut world = world();
    assert!(world.is_scrubbing());
    world.listing.pools[1].scan = "scrub repaired 0B".into();
    assert!(!world.is_scrubbing());
}
