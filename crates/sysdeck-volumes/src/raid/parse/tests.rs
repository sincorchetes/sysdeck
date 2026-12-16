use std::collections::HashMap;

use super::*;
use crate::props::tests::{path, props, var};

const RAID: &str = "/org/freedesktop/UDisks2/mdraid/0123_abcd";
const SDA1: &str = "/org/freedesktop/UDisks2/block_devices/sda1";
const SDB1: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";
const MD0: &str = "/org/freedesktop/UDisks2/block_devices/md0";

fn block(device: &str, extra: Vec<(&'static str, OwnedVariant)>) -> Interfaces {
    let mut items = vec![
        ("Device", var(format!("{device}\0").into_bytes())),
        ("Size", var(1_u64 << 30)),
    ];
    items.extend(extra);
    HashMap::from([("org.freedesktop.UDisks2.Block".to_owned(), props(items))])
}

fn member(
    block: &str,
    slot: i32,
    states: &[&str],
) -> (
    OwnedObjectPath,
    i32,
    Vec<String>,
    u64,
    HashMap<String, OwnedVariant>,
) {
    (
        path(block),
        slot,
        states.iter().map(|s| (*s).to_owned()).collect(),
        3,
        HashMap::new(),
    )
}

fn array(extra: Vec<(&'static str, OwnedVariant)>) -> Interfaces {
    let mut items = vec![
        ("Name", var("home:data")),
        ("UUID", var("0123:abcd")),
        ("Level", var("raid1")),
        ("Size", var(1_u64 << 30)),
        ("Running", var(true)),
        ("Degraded", var(1_u32)),
        ("NumDevices", var(2_u32)),
        ("SyncAction", var("recover")),
        ("SyncCompleted", var(0.25_f64)),
        (
            "ActiveDevices",
            var(vec![
                member(SDA1, 0, &["in_sync"]),
                member(SDB1, -1, &["spare"]),
            ]),
        ),
    ];
    items.extend(extra);
    HashMap::from([(IF_RAID.to_owned(), props(items))])
}

fn objects() -> Objects {
    let face = vec![("MDRaid", var(path(RAID)))];
    [
        (RAID, array(vec![])),
        (SDA1, block("/dev/sda1", vec![])),
        (SDB1, block("/dev/sdb1", vec![])),
        (MD0, block("/dev/md0", face)),
    ]
    .into_iter()
    .map(|(p, i)| (path(p), i))
    .collect()
}

#[test]
fn an_array_says_what_it_is_and_who_belongs() {
    let snapshot = snapshot(&objects());
    let [array] = &snapshot.arrays[..] else {
        panic!("one array");
    };
    assert_eq!(
        (array.name.as_str(), array.level.as_str()),
        ("home:data", "raid1")
    );
    assert!(array.running);
    assert_eq!((array.degraded, array.devices), (1, 2));
    assert_eq!(
        (array.sync_action.as_str(), array.sync_permille),
        ("recover", 250)
    );
    assert_eq!(array.device, "/dev/md0");
    assert_eq!(array.face.as_deref(), Some(MD0));
    let devices: Vec<_> = array
        .members
        .iter()
        .map(|m| (m.device.as_str(), m.slot, m.is_spare()))
        .collect();
    assert_eq!(devices, [("/dev/sda1", 0, false), ("/dev/sdb1", -1, true)]);
    assert_eq!(array.members[0].read_errors, 3);
    assert!(snapshot.array(RAID).is_some() && snapshot.array("/x").is_none());
}

#[test]
fn a_member_that_is_not_known_is_a_question_mark() {
    let mut objects = objects();
    objects.remove(&path(SDB1));
    let snapshot = snapshot(&objects);
    let missing = &snapshot.arrays[0].members[1];
    assert_eq!(
        (missing.device.as_str(), missing.block.as_deref()),
        ("?", None)
    );
}

#[test]
fn an_array_that_is_stopped_has_no_face() {
    let mut objects = objects();
    objects.remove(&path(MD0));
    let snapshot = snapshot(&objects);
    assert_eq!(snapshot.arrays[0].face, None);
    assert_eq!(snapshot.arrays[0].device, "");
}

#[test]
fn what_is_out_of_place_or_odd_is_left_out_or_cut() {
    let mut objects = objects();
    objects.insert(
        path("/org/freedesktop/UDisks2/block_devices/not_array"),
        array(vec![]),
    );
    objects.insert(
        path("/org/freedesktop/UDisks2/mdraid/odd"),
        array(vec![
            ("SyncCompleted", var(7.0_f64)),
            ("Name", var("a\u{7}b")),
        ]),
    );
    let snapshot = snapshot(&objects);
    assert_eq!(snapshot.arrays.len(), 2);
    let odd = snapshot
        .array("/org/freedesktop/UDisks2/mdraid/odd")
        .unwrap();
    assert_eq!((odd.sync_permille, odd.name.as_str()), (1000, "a b"));
}

#[test]
fn arrays_are_sorted_by_name_and_bounded() {
    let many: Objects = (0..MAX_ARRAYS + 5)
        .map(|n| {
            (
                path(&format!("/org/freedesktop/UDisks2/mdraid/a{n:03}")),
                array(vec![("Name", var(format!("n{:03}", MAX_ARRAYS + 5 - n)))]),
            )
        })
        .collect();
    let snapshot = snapshot(&many);
    assert_eq!(snapshot.arrays.len(), MAX_ARRAYS);
    assert!(snapshot.arrays.windows(2).all(|w| w[0].name <= w[1].name));
}

#[test]
fn the_members_are_bounded() {
    let crowd: Vec<_> = (0..MAX_MEMBERS + 9)
        .map(|_| member(SDA1, 0, &["in_sync"]))
        .collect();
    let mut objects = objects();
    objects.insert(path(RAID), array(vec![("ActiveDevices", var(crowd))]));
    assert_eq!(snapshot(&objects).arrays[0].members.len(), MAX_MEMBERS);
}

#[test]
fn only_the_paths_of_arrays_are_sent_back() {
    assert!(is_array_path(RAID));
    for bad in [
        "",
        "/",
        "/org/freedesktop/UDisks2/mdraid/",
        "/org/freedesktop/UDisks2/mdraid/../x",
        "/org/freedesktop/UDisks2/mdraid/a b",
        SDA1,
        "/etc",
    ] {
        assert!(!is_array_path(bad), "{bad}");
    }
}

#[test]
fn the_work_done_is_in_thousandths_and_never_out_of_range() {
    assert_eq!(permille(Some(0.0)), 0);
    assert_eq!(permille(Some(0.2504)), 250);
    assert_eq!(permille(Some(1.0)), 1000);
    assert_eq!(permille(Some(-4.0)), 0);
    assert_eq!(permille(Some(9.0)), 1000);
    assert_eq!(permille(Some(f64::NAN)), 0);
    assert_eq!(permille(Some(f64::INFINITY)), 0);
    assert_eq!(permille(None), 0);
}
