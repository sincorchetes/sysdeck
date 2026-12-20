//! A Btrfs subvolume as a source: the UUID of its file system and its path inside it, in a grammar
//! that is narrower than Btrfs's, and no way to take it for a volume or a dataset.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::*;

const UUID: &str = "3b2c7e0a-91d4-4f6b-8a15-0c9e7d2f4b61";
const OTHER: &str = "3b2c7e0a-91d4-4f6b-8a15-0c9e7d2f4b62";

fn btrfs(path: &str) -> String {
    format!("btrfs:{UUID}/{path}")
}

#[test]
fn a_subvolume_is_read_back_as_written_and_is_neither_a_volume_nor_a_dataset() {
    for path in [
        "@home",
        "@",
        "@/var/log",
        "data/b.c_d+e-f",
        "a1",
        "_x",
        "x@y",
    ] {
        let text = btrfs(path);
        let source = Source::parse(&text).unwrap();
        assert_eq!(source.to_string(), text);
        assert!(matches!(source, Source::Btrfs { .. }), "{text}");
    }
    assert!(matches!(
        Source::parse("vg0/data").unwrap(),
        Source::Lvm { .. }
    ));
    assert!(matches!(
        Source::parse("zfs:tank/data").unwrap(),
        Source::Zfs(_)
    ));
    let Source::Btrfs { fs, subvolume } = Source::parse(&btrfs("@/var")).unwrap() else {
        panic!("a Btrfs source");
    };
    assert_eq!((fs.as_str(), subvolume.as_str()), (UUID, "@/var"));
}

#[test]
fn what_is_not_a_subvolume_of_a_file_system_is_refused_with_a_rule() {
    let mut bad = vec![
        "btrfs:".to_owned(),
        format!("btrfs:{UUID}"),
        format!("btrfs:{UUID}/"),
        format!("btrfs:/{UUID}"),
        format!("btrfs:{}/@home", UUID.to_uppercase()),
        format!("btrfs:{}/@home", &UUID[1..]),
        format!("btrfs:{}x/@home", UUID),
        format!("btrfs:{}/@home", UUID.replace('-', "")),
        format!("btrfs:{}/@home", UUID.replace('3', "g")),
        "btrfs:@home".to_owned(),
        "BTRFS:x".to_owned(),
    ];
    for path in [
        "/",
        "//",
        "/@home",
        "@home/",
        "@home//b",
        ".",
        "..",
        "../x",
        "@home/..",
        "@home/./b",
        ".sysdeck-backup",
        ".hidden",
        "-x",
        "+x",
        "@home b",
        "@home\n",
        "a~b",
        "a=b",
        "a:b",
        "a;b",
        "a$b",
        "a`b",
        "a\\b",
        "a\"b",
        "a'b",
        "a*b",
        "a?b",
        "a#b",
        "a%b",
        "dé",
        "a\0b",
        "a\tb",
    ] {
        bad.push(btrfs(path));
    }
    for text in &bad {
        assert!(Source::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn the_longest_path_and_the_deepest_are_taken_and_one_more_is_not() {
    let level = |n: usize| "a".repeat(n);
    assert!(SubvolumePath::new(&level(200)).is_ok());
    assert!(SubvolumePath::new(&level(201)).is_err());
    let deep = |n: usize| vec!["a"; n].join("/");
    assert!(SubvolumePath::new(&deep(16)).is_ok());
    assert!(SubvolumePath::new(&deep(17)).is_err());
    assert!(SubvolumePath::new("").is_err());
    // The file of the calendar made of the longest source is a file name.
    let longest = Source::parse(&btrfs(&level(200))).unwrap();
    assert!(
        longest.file_name().len() <= 255,
        "{}",
        longest.file_name().len()
    );
}

#[test]
fn the_file_of_the_calendar_is_one_for_each_source_and_never_one_of_another_kind() {
    let sources = [
        "vg0/data".to_owned(),
        "zfs:tank/data".to_owned(),
        btrfs("@home"),
        btrfs("@/home"),
        btrfs("@~home"),
        format!("btrfs:{OTHER}/@home"),
        btrfs("a/b/c"),
        btrfs("a/b~c"),
    ];
    // `~` is not in the grammar of a path: the last two are not sources, and the rest differ.
    let good: Vec<Source> = sources
        .iter()
        .filter_map(|t| Source::parse(t).ok())
        .collect();
    assert_eq!(good.len(), 6);
    let files: Vec<String> = good.iter().map(Source::file_name).collect();
    assert_eq!(files[0], "vg0~data");
    assert_eq!(files[1], "zfs=tank~data");
    assert_eq!(files[2], format!("btrfs={UUID}~@home"));
    assert_eq!(files[3], format!("btrfs={UUID}~@~home"));
    for (n, a) in files.iter().enumerate() {
        for b in &files[n + 1..] {
            assert_ne!(a, b);
        }
        assert!(!a.contains('/') && !a.starts_with('.'), "{a}");
    }
}

#[test]
fn the_file_system_is_named_by_one_spelling_of_its_uuid() {
    assert_eq!(FsUuid::new(UUID).unwrap().to_string(), UUID);
    assert_eq!(BTRFS_PREFIX, "btrfs:");
    for bad in [
        "",
        "x",
        &UUID.to_uppercase(),
        &UUID[..35],
        &format!("{UUID}0"),
        "00000000-0000-0000-0000-00000000000g",
    ] {
        assert!(FsUuid::new(bad).is_err(), "{bad:?}");
    }
    assert!(FsUuid::new("00000000-0000-0000-0000-000000000000").is_ok());
    assert!(FsUuid::new("ffffffff-ffff-ffff-ffff-ffffffffffff").is_ok());
}

#[test]
fn a_list_takes_a_subvolume_only_where_the_layer_of_btrfs_is_on() {
    let text = format!("vg0/data /d\nzfs:tank/home /h\n{} /home\n", btrfs("@home"));
    assert!(VolumeList::parse(&text).is_err());
    assert_eq!(
        VolumeList::parse_sources(&text),
        Err(SnapError::Invalid("the layer of Btrfs is not on")),
        "not read as if it had none"
    );
    let list = VolumeList::parse_all(&text).unwrap();
    assert_eq!(list.len(), 3);
    let home = Source::parse(&btrfs("@home")).unwrap();
    assert!(list.contains_source(&home));
    assert_eq!(list.recorded_of(&home), Some("/home"));
    assert_eq!(list.iter().count(), 1, "only the volume is a volume of LVM");
    assert!(!list.contains_source(&Source::parse(&btrfs("@other")).unwrap()));
    let kinds: Vec<String> = list.sources().map(ToString::to_string).collect();
    assert_eq!(kinds, ["vg0/data", "zfs:tank/home", &btrfs("@home")]);
    // Once, and not past the most.
    assert!(VolumeList::parse_all(&format!("{0}\n{0}\n", btrfs("@home"))).is_err());
    assert!(VolumeList::parse_all(&format!("{}\n", btrfs("../x"))).is_err());
    let many: String = (0..257)
        .map(|n| format!("{}\n", btrfs(&format!("v{n}"))))
        .collect();
    assert!(VolumeList::parse_all(&many).is_err());
    let most: String = (0..256)
        .map(|n| format!("{}\n", btrfs(&format!("v{n}"))))
        .collect();
    assert_eq!(VolumeList::parse_all(&most).unwrap().len(), 256);
}
