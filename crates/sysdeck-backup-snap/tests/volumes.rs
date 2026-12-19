#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::*;

fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

#[test]
fn a_list_is_one_volume_a_line_with_comments_and_blank_lines_allowed() {
    let list = VolumeList::parse("# the data\nvg0/data\n\nvg0/home\nvg-1/a.b_c+d\n").unwrap();
    assert_eq!(list.len(), 3);
    assert!(!list.is_empty());
    assert!(list.contains(&name("vg0"), &name("data")));
    assert!(list.contains(&name("vg-1"), &name("a.b_c+d")));
    assert!(!list.contains(&name("vg0"), &name("other")));
    assert!(
        !list.contains(&name("vg1"), &name("data")),
        "the group counts too"
    );
    assert!(
        !list.contains(&name("data"), &name("vg0")),
        "and so does the order"
    );
    assert_eq!(list.iter().count(), 3);
    assert!(VolumeList::parse("").unwrap().is_empty());
    assert!(VolumeList::parse("# nothing\n\n").unwrap().is_empty());
    assert_eq!(VolumeList::default(), VolumeList::parse("").unwrap());
}

#[test]
fn a_line_that_is_not_exactly_a_volume_makes_the_whole_list_wrong() {
    for text in [
        "vg0",
        "/data",
        "vg0/",
        "vg0//data",
        "vg0/a/b",
        " vg0/data",
        "vg0/data ",
        "vg0 /data",
        "vg0/data\t",
        "vg0/-data",
        "-vg0/data",
        "vg0/..",
        "vg0/data;rm",
        "vg0/d\u{e9}",
        "#vg0/data\nvg0",
        "vg0/data\nvg0/data",
        "vg0/data\r\n",
    ] {
        assert!(VolumeList::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_list_has_a_bound() {
    let many = |n: usize| (0..n).map(|i| format!("vg0/v{i}\n")).collect::<String>();
    assert_eq!(
        VolumeList::parse(&many(MAX_VOLUMES)).unwrap().len(),
        MAX_VOLUMES
    );
    assert!(VolumeList::parse(&many(MAX_VOLUMES + 1)).is_err());
}

#[test]
fn a_line_may_say_the_path_the_volume_is_recorded_under() {
    let list =
        VolumeList::parse("vg0/home /home\nvg0/data\nvg0/my-srv /srv/my data\nvg0/r /\n").unwrap();
    assert_eq!(list.recorded(&name("vg0"), &name("home")), Some("/home"));
    assert_eq!(list.recorded(&name("vg0"), &name("data")), None);
    assert_eq!(
        list.recorded(&name("vg0"), &name("my-srv")),
        Some("/srv/my data")
    );
    assert_eq!(list.recorded(&name("vg0"), &name("r")), Some("/"));
    assert_eq!(list.recorded(&name("vg0"), &name("absent")), None);
    assert_eq!(list.recorded(&name("vg1"), &name("home")), None);
    assert!(list.contains(&name("vg0"), &name("home")));
}

#[test]
fn a_recorded_path_that_is_not_plain_makes_the_whole_list_wrong() {
    let long = format!("vg0/a /{}", "x".repeat(4096));
    let just = format!("vg0/a /{}", "x".repeat(4095));
    assert!(VolumeList::parse(&long).is_err());
    assert!(VolumeList::parse(&just).is_ok());
    for text in [
        "vg0/a ",
        "vg0/a home",
        "vg0/a /home/",
        "vg0/a //home",
        "vg0/a /home//x",
        "vg0/a /./x",
        "vg0/a /home/../etc",
        "vg0/a /..",
        "vg0/a /ho\tme",
        "vg0/a /ho\rme",
        "vg0/a /ho\u{7f}me",
        "vg0/a  /home",
        "vg0 /a /home",
    ] {
        assert!(VolumeList::parse(text).is_err(), "{text:?}");
    }
}
