use super::*;

fn block(path: &str) -> Block {
    Block {
        path: path.into(),
        device: format!("/dev/{path}"),
        size: 1 << 30,
        ..Block::default()
    }
}

fn disk_with_two_partitions() -> Blocks {
    let mut one = block("sda1");
    one.table_of = Some("sda".into());
    let mut two = block("sda2");
    two.table_of = Some("sda".into());
    Blocks(vec![block("sda"), one, two, block("sdb")])
}

#[test]
fn a_device_with_nothing_on_it_is_free() {
    assert_eq!(check_free(&disk_with_two_partitions(), "sdb"), Ok(()));
    assert_eq!(check_free(&disk_with_two_partitions(), "sda"), Ok(()));
}

#[test]
fn a_device_that_is_not_there_is_gone() {
    assert_eq!(
        check_free(&disk_with_two_partitions(), "nothing"),
        Err(Denial::Gone)
    );
}

#[test]
fn what_hangs_from_a_device_counts_as_the_device() {
    let mut blocks = disk_with_two_partitions();
    blocks.0[2].mounts = vec!["/mnt/data".into()];
    assert_eq!(check_free(&blocks, "sda"), Err(Denial::InUse));
    assert_eq!(check_free(&blocks, "sda2"), Err(Denial::InUse));
    assert_eq!(check_free(&blocks, "sda1"), Ok(()));
    assert_eq!(check_free(&blocks, "sdb"), Ok(()));
}

#[test]
fn the_system_is_never_touched_even_through_its_disk() {
    for mount in CRITICAL_MOUNTS {
        let mut blocks = disk_with_two_partitions();
        blocks.0[1].mounts = vec![mount.into()];
        assert_eq!(check_free(&blocks, "sda"), Err(Denial::Critical), "{mount}");
    }
    let mut blocks = disk_with_two_partitions();
    blocks.0[1].mounts = vec!["/home".into(), "/boot2".into()];
    assert_eq!(
        check_free(&blocks, "sda"),
        Err(Denial::InUse),
        "not a critical one"
    );
}

#[test]
fn swap_and_an_opened_volume_are_in_use() {
    let mut blocks = disk_with_two_partitions();
    blocks.0[1].swap_active = true;
    assert_eq!(check_free(&blocks, "sda"), Err(Denial::InUse));
    let mut locked = disk_with_two_partitions();
    locked.0[1].cleartext = Some("dm0".into());
    assert_eq!(check_free(&locked, "sda1"), Err(Denial::InUse));
}

#[test]
fn the_contents_of_a_volume_that_is_opened_are_part_of_its_tree() {
    let mut backing = block("sdc");
    backing.cleartext = Some("dm0".into());
    let mut inside = block("dm0");
    inside.crypto_backing = Some("sdc".into());
    inside.mounts = vec!["/".into()];
    let blocks = Blocks(vec![backing, inside]);
    assert_eq!(check_free(&blocks, "sdc"), Err(Denial::Critical));
    assert_eq!(tree(&blocks, "sdc").len(), 2);
}

#[test]
fn a_tree_is_bounded_and_does_not_loop() {
    let mut a = block("a");
    a.cleartext = Some("b".into());
    let mut b = block("b");
    b.cleartext = Some("a".into());
    let blocks = Blocks(vec![a, b]);
    assert_eq!(tree(&blocks, "a").len(), 2);
    let chain: Vec<Block> = (0..10)
        .map(|n| {
            let mut x = block(&format!("n{n}"));
            x.cleartext = Some(format!("n{}", n + 1));
            x
        })
        .collect();
    assert_eq!(tree(&Blocks(chain), "n0").len(), DEPTH + 1);
}
