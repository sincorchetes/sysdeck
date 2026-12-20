//! What is backed up, as a logical volume or as a ZFS dataset: one grammar, and no way to take one
//! for the other.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::*;

fn zfs(text: &str) -> Source {
    Source::parse(text).unwrap()
}

#[test]
fn a_volume_and_a_dataset_are_told_apart_by_their_prefix_and_read_back_as_written() {
    for text in [
        "vg0/data",
        "vg-1/a.b_c+d",
        "zfs:tank",
        "zfs:tank/home/alice",
        "zfs:a.b_c:d-e/f1",
    ] {
        assert_eq!(Source::parse(text).unwrap().to_string(), text);
    }
    assert!(matches!(zfs("vg0/data"), Source::Lvm { .. }));
    assert!(matches!(zfs("zfs:tank/data"), Source::Zfs(_)));
}

#[test]
fn what_is_not_a_source_is_refused() {
    for bad in [
        "",
        "vg0",
        "/",
        "vg0/",
        "/lv",
        "vg0/lv/extra",
        "zfs:",
        "zfs:/",
        "zfs:tank/",
        "zfs:/tank",
        "zfs:tank//data",
        "zfs:tank/da ta",
        "zfs:tank/da\tta",
        "zfs:tank/data@snap",
        "zfs:tank#bm",
        "zfs:-tank",
        "zfs:tank/-data",
        "zfs:tank/_data",
        "zfs:tank/.data",
        "zfs:tank/..",
        "zfs:ta\u{e9}nk",
        "zfs:tank\n",
        " zfs:tank",
        "zfs:tank ",
        "ZFS:tank",
        "zfs ",
        "tank:zfs/data",
        "vg0:x/lv",
    ] {
        assert!(Source::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_dataset_has_a_limit_of_length_and_of_levels() {
    let longest = "a".repeat(255);
    assert!(ZfsName::new(&longest).is_ok());
    assert!(ZfsName::new(&format!("{longest}a")).is_err());
    let deepest = vec!["a"; 32].join("/");
    assert!(ZfsName::new(&deepest).is_ok());
    let too_deep = vec!["a"; 33].join("/");
    assert!(ZfsName::new(&too_deep).is_err());
}

#[test]
fn the_pool_is_the_first_level() {
    assert_eq!(ZfsName::new("tank/a/b").unwrap().pool(), "tank");
    assert_eq!(ZfsName::new("tank").unwrap().pool(), "tank");
    assert_eq!(ZfsName::new("tank/a").unwrap().as_str(), "tank/a");
}

#[test]
fn each_source_has_its_own_file_and_two_never_share_one() {
    let names = [
        "vg0/data",
        "vg0/zfs",
        "zfs/tank",
        "zfs:tank",
        "zfs:tank/data",
        "zfs:tank/data/a",
        "zfs:tank~data",
    ];
    // The last one is not a dataset, and the others are all different from each other.
    assert!(Source::parse(names[6]).is_err());
    let files: Vec<String> = names[..6].iter().map(|n| zfs(n).file_name()).collect();
    assert_eq!(
        files[0], "vg0~data",
        "an LVM volume has the name it always had"
    );
    assert_eq!(files[3], "zfs=tank");
    assert_eq!(files[5], "zfs=tank~data~a");
    for (n, a) in files.iter().enumerate() {
        for b in &files[n + 1..] {
            assert_ne!(a, b);
        }
    }
    assert!(
        files
            .iter()
            .all(|f| !f.contains('/') && !f.starts_with('.'))
    );
}

#[test]
fn a_list_with_datasets_is_read_only_when_it_is_asked_to_be() {
    let text = "vg0/data /data\nzfs:tank/home /home\n# a comment\nzfs:tank\n";
    assert_eq!(
        VolumeList::parse(text),
        Err(SnapError::Invalid("the layer of ZFS is not on"))
    );
    let list = VolumeList::parse_sources(text).unwrap();
    assert_eq!(list.len(), 3);
    let sources: Vec<String> = list.sources().map(ToString::to_string).collect();
    assert_eq!(sources, ["vg0/data", "zfs:tank/home", "zfs:tank"]);
    assert_eq!(
        list.iter().count(),
        1,
        "the logical volumes are what LVM goes through"
    );
    assert_eq!(list.recorded_of(&zfs("zfs:tank/home")), Some("/home"));
    assert_eq!(list.recorded_of(&zfs("zfs:tank")), None);
    assert_eq!(list.recorded_of(&zfs("zfs:tank/other")), None);
    let (vg, lv) = (LvmName::new("vg0").unwrap(), LvmName::new("data").unwrap());
    assert_eq!(list.recorded(&vg, &lv), Some("/data"));
    assert!(list.contains(&vg, &lv));
}

#[test]
fn a_dataset_is_listed_once_and_counts_for_the_limit() {
    assert!(VolumeList::parse_sources("zfs:tank/a\nzfs:tank/a\n").is_err());
    assert!(VolumeList::parse_sources("zfs:tank/a\nzfs:tank/b\n").is_ok());
    let full: String = (0..256).map(|n| format!("zfs:tank/d{n}\n")).collect();
    assert_eq!(VolumeList::parse_sources(&full).unwrap().len(), 256);
    let over = format!("{full}vg/lv\n");
    assert_eq!(
        VolumeList::parse_sources(&over),
        Err(SnapError::Invalid("too many volumes"))
    );
}

#[test]
fn a_dataset_line_follows_the_same_rules_of_the_recorded_path() {
    assert!(VolumeList::parse_sources("zfs:tank /a/../b\n").is_err());
    assert!(VolumeList::parse_sources("zfs:tank relative\n").is_err());
    assert!(VolumeList::parse_sources("zfs:tank  /a\n").is_err());
    assert!(VolumeList::parse_sources("zfs:tank /a\r\n").is_err());
}

#[test]
fn a_colon_is_a_part_of_a_dataset_and_a_second_prefix_is_not_a_second_kind() {
    let source = zfs("zfs:zfs:tank");
    assert_eq!(source.to_string(), "zfs:zfs:tank");
    assert!(matches!(source, Source::Zfs(ref name) if name.as_str() == "zfs:tank"));
}

#[test]
fn the_list_says_whether_it_has_a_source_of_either_kind() {
    let list = VolumeList::parse_sources("vg0/data /d\nzfs:tank/home /h\n").unwrap();
    let lvm = Source::parse("vg0/data").unwrap();
    let zfs = Source::parse("zfs:tank/home").unwrap();
    assert!(list.contains_source(&lvm) && list.contains_source(&zfs));
    assert!(!list.contains_source(&Source::parse("vg0/other").unwrap()));
    assert!(!list.contains_source(&Source::parse("zfs:tank/other").unwrap()));
    assert!(!list.contains_source(&Source::parse("zfs:vg0/data").unwrap()));
}
