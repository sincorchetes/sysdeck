#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::symlink;

use sysdeck_backup_capture::{
    BUILT_IN, ExcludeError, Exclusions, load_exclusions, parse_exclusions,
};
use sysdeck_backup_snap::LvmName;
use sysdeck_testutil::TempDir;

fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

fn strings(list: &Exclusions, vg: &str, lv: &str) -> Vec<String> {
    list.for_volume(&name(vg), &name(lv))
        .patterns
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect()
}

#[test]
fn the_fixed_list_is_always_there_first_and_nothing_removes_it() {
    let list = Exclusions::default();
    let applied = list.for_volume(&name("vg0"), &name("home"));
    assert_eq!((applied.built_in, applied.listed), (4, 0));
    assert_eq!(strings(&list, "vg0", "home"), BUILT_IN);
    assert_eq!(BUILT_IN, ["/nix/store", "/var/cache", "/tmp", "/var/tmp"]);
    let given = parse_exclusions("*: /tmp\n").unwrap();
    assert_eq!(given.for_volume(&name("vg0"), &name("home")).built_in, 4);
}

#[test]
fn a_pattern_is_for_every_volume_or_for_one_and_only_for_that_one() {
    let list = parse_exclusions(
        "# what is left out\n\n*: *.swp\nvg0/home: /downloads\nvg0/data: /scratch\nvg1/home: /other\n",
    )
    .unwrap();
    let home = list.for_volume(&name("vg0"), &name("home"));
    assert_eq!((home.built_in, home.listed), (4, 2));
    assert_eq!(strings(&list, "vg0", "home")[4..], ["*.swp", "/downloads"]);
    assert_eq!(strings(&list, "vg0", "data")[4..], ["*.swp", "/scratch"]);
    assert_eq!(strings(&list, "vg1", "home")[4..], ["*.swp", "/other"]);
    assert_eq!(strings(&list, "vg2", "none")[4..], ["*.swp"]);
}

#[test]
fn a_pattern_may_hold_spaces_and_colons_in_its_middle() {
    let list = parse_exclusions("vg0/home: /my docs/a: b\n").unwrap();
    assert_eq!(strings(&list, "vg0", "home")[4..], ["/my docs/a: b"]);
}

#[test]
fn anything_that_is_not_exactly_a_line_of_the_list_is_refused() {
    for (text, why) in [
        ("*:*.swp\n", "no space after the colon"),
        ("*.swp\n", "no scope"),
        ("home: *.swp\n", "a scope with no volume group"),
        ("vg0/: *.swp\n", "an empty name"),
        ("vg0/ho me: *.swp\n", "a name with a space"),
        ("vg0/home/x: *.swp\n", "a third part"),
        ("*: \n", "an empty pattern"),
        ("*:  *.swp\n", "a space at the start"),
        ("*: *.swp \n", "a space at the end"),
        ("*: *.swp\r\n", "a carriage return"),
        ("*: !keep\n", "an inclusion"),
        ("*: a\tb\n", "a control character"),
        ("*: a\u{202e}b\n", "an override of the direction"),
        ("*: *.swp\n*: *.swp\n", "a line twice"),
    ] {
        assert!(
            matches!(parse_exclusions(text), Err(ExcludeError::Malformed(_))),
            "{why}: {text:?}"
        );
    }
}

#[test]
fn a_pattern_that_leaves_out_everything_is_refused() {
    for pattern in ["*", "**", "/", "/*", "/**", "**/*", "/**/*", "***", "*/"] {
        for scope in ["*", "vg0/home"] {
            let text = format!("{scope}: {pattern}\n");
            assert_eq!(
                parse_exclusions(&text),
                Err(ExcludeError::Malformed(
                    "a pattern that leaves out everything"
                )),
                "{text:?}"
            );
        }
    }
    for pattern in ["*.tmp", "/*.tmp", "a/*", "/**/cache", "**/tmp"] {
        assert!(
            parse_exclusions(&format!("*: {pattern}\n")).is_ok(),
            "{pattern}"
        );
    }
}

#[test]
fn the_count_and_the_size_of_the_list_are_bounded() {
    let lines = |n: usize| (0..n).map(|i| format!("*: p{i}\n")).collect::<String>();
    assert_eq!(
        strings(&parse_exclusions(&lines(128)).unwrap(), "a", "b").len(),
        4 + 128
    );
    assert_eq!(
        parse_exclusions(&lines(129)),
        Err(ExcludeError::Malformed("at most 128 lines"))
    );
    let long = format!("*: {}\n", "x".repeat(513));
    assert!(matches!(
        parse_exclusions(&long),
        Err(ExcludeError::Malformed(_))
    ));
    let edge = format!("*: {}\n", "x".repeat(512));
    assert!(parse_exclusions(&edge).is_ok());
}

#[test]
fn no_file_is_the_fixed_list_and_a_file_that_is_there_must_be_right() {
    let dir = TempDir::new("exclude-load");
    let at = dir.path().join("backup-exclude");
    assert_eq!(load_exclusions(&at), Ok(Exclusions::default()));
    fs::write(&at, "*: *.swp\n").unwrap();
    assert_eq!(
        strings(&load_exclusions(&at).unwrap(), "a", "b")[4..],
        ["*.swp"]
    );
    fs::write(&at, "nonsense\n").unwrap();
    assert!(matches!(
        load_exclusions(&at),
        Err(ExcludeError::Malformed(_))
    ));
    fs::write(&at, [0xff, 0xfe]).unwrap();
    assert_eq!(
        load_exclusions(&at),
        Err(ExcludeError::Unreadable),
        "not text"
    );
}

#[test]
fn a_link_a_folder_and_a_file_that_is_too_long_are_not_the_list() {
    let dir = TempDir::new("exclude-bad");
    let real = dir.path().join("real");
    fs::write(&real, "*: *.swp\n").unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    assert_eq!(
        load_exclusions(&link),
        Err(ExcludeError::Unreadable),
        "a link is not followed"
    );
    assert!(load_exclusions(dir.path()).is_err(), "a folder");
    let long = dir.path().join("long");
    fs::write(&long, format!("# {}\n", "x".repeat(128 * 1024))).unwrap();
    assert!(matches!(
        load_exclusions(&long),
        Err(ExcludeError::Malformed(_))
    ));
    let edge = dir.path().join("edge");
    let line = "*: *.swp\n";
    fs::write(
        &edge,
        format!("{line}#{}\n", "x".repeat(128 * 1024 - line.len() - 2)),
    )
    .unwrap();
    assert_eq!(fs::metadata(&edge).unwrap().len(), 128 * 1024);
    assert!(
        load_exclusions(&edge).is_ok(),
        "exactly the limit is still a list"
    );
}

#[test]
fn what_is_left_out_of_a_dataset_is_asked_by_its_own_scope_and_never_by_a_volume_that_looks_like_it()
 {
    use sysdeck_backup_snap::Source;
    let list = parse_exclusions("*: *.swp\nzfs:tank/home: /cache\nvg0/home: /downloads\n").unwrap();
    let zfs = |text: &str| Source::parse(&format!("zfs:{text}")).unwrap();
    let patterns = |source: &Source| -> Vec<String> {
        list.for_source(source)
            .patterns
            .iter()
            .skip(BUILT_IN.len())
            .map(|p| p.as_str().to_owned())
            .collect()
    };
    assert_eq!(patterns(&zfs("tank/home")), ["*.swp", "/cache"]);
    assert_eq!(patterns(&zfs("tank/other")), ["*.swp"]);
    assert_eq!(
        patterns(&zfs("vg0/home")),
        ["*.swp"],
        "a dataset is not a volume"
    );
    assert_eq!(
        patterns(&Source::parse("tank/home").unwrap()),
        ["*.swp"],
        "a volume is not a dataset"
    );
    assert_eq!(
        patterns(&Source::parse("vg0/home").unwrap()),
        ["*.swp", "/downloads"]
    );
}

#[test]
fn a_scope_that_is_neither_a_volume_nor_a_dataset_stops_the_copy() {
    for line in [
        "zfs:: /a",
        "zfs:-x/y: /a",
        "zfs:tank/../x: /a",
        "tank: /a",
        "ZFS:tank/home: /a",
    ] {
        assert!(
            matches!(parse_exclusions(line), Err(ExcludeError::Malformed(_))),
            "{line}"
        );
    }
}

#[test]
fn what_is_left_out_of_a_subvolume_is_asked_by_its_own_scope() {
    use sysdeck_backup_snap::Source;
    let fs = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
    let list = parse_exclusions(&format!("btrfs:{fs}/@home: /cache\n*: *.swp\n")).unwrap();
    let patterns = |text: &str| -> Vec<String> {
        list.for_source(&Source::parse(text).unwrap())
            .patterns
            .iter()
            .skip(BUILT_IN.len())
            .map(|p| p.as_str().to_owned())
            .collect()
    };
    assert_eq!(patterns(&format!("btrfs:{fs}/@home")), ["/cache", "*.swp"]);
    assert_eq!(patterns(&format!("btrfs:{fs}/@other")), ["*.swp"]);
    assert_eq!(patterns("vg0/home"), ["*.swp"]);
    assert!(parse_exclusions(&format!("btrfs:{fs}/../x: /a\n")).is_err());
}
