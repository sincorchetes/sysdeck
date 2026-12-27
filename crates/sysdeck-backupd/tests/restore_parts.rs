//! The pieces of the restore of the service: the places, the people, and what is made of an answer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_wire::{Kind, RestoreCounts};
use sysdeck_backupd::places::Places;
use sysdeck_backupd::restore_error::RestoreError;
use sysdeck_backupd::restore_parts::{
    People, Person, counts_map, fresh_run, hex64, kind_word, shaped,
};

#[test]
fn there_is_one_place_for_each_person_and_two_in_all_and_nobody_waits() {
    let places = Places::default();
    let first = places.take(1000).unwrap();
    assert!(
        matches!(places.take(1000), Err(RestoreError::Busy(_))),
        "the same person has one"
    );
    let second = places.take(1001).unwrap();
    assert_eq!(places.going(), 2);
    assert!(
        matches!(places.take(1002), Err(RestoreError::Busy(_))),
        "and two in all"
    );
    drop(first);
    assert_eq!(places.going(), 1);
    let third = places.take(1002).unwrap();
    assert!(places.take(1000).is_ok() || places.going() == 2);
    drop((second, third));
    assert_eq!(places.going(), 0, "every place is given back");
}

#[test]
fn a_place_is_given_back_when_the_call_that_held_it_is_cut_short() {
    let places = Places::default();
    let held = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _place = places.take(1000).unwrap();
        panic!("the call came to an end in the worst way");
    }));
    assert!(held.is_err());
    assert_eq!(places.going(), 0);
    assert!(places.take(1000).is_ok());
}

#[test]
fn a_person_has_a_user_in_the_range_and_a_group_in_the_range_and_the_first_group_that_is_one_is_theirs()
 {
    let people = People {
        uids: 1000..2000,
        gids: 100..200,
    };
    assert_eq!(
        people.person(1000, &[1, 150, 160], None),
        Some(Person {
            uid: 1000,
            gid: 150
        })
    );
    assert_eq!(
        people.person(1999, &[100], None),
        Some(Person {
            uid: 1999,
            gid: 100
        })
    );
    assert_eq!(
        people.person(2000, &[150], None),
        None,
        "the user is past the people"
    );
    assert_eq!(
        people.person(999, &[150], None),
        None,
        "the user is one of the system"
    );
    assert_eq!(
        people.person(1500, &[99, 200], None),
        None,
        "no group is one of a person's"
    );
    assert_eq!(
        people.person(1500, &[], None),
        None,
        "the bus did not say any"
    );
    let system = People::of_the_system();
    assert!(system.person(0, &[0], None).is_none() && system.person(1000, &[100], None).is_some());
    assert!(
        system.person(59_999, &[59_999], None).is_some()
            && system.person(60_000, &[100], None).is_none()
    );
}

#[test]
fn an_id_is_64_lowercase_digits_and_a_request_has_to_be_one_that_the_class_reads() {
    assert!(hex64(&"a".repeat(64)).is_ok());
    for bad in [
        "",
        &"a".repeat(63),
        &"a".repeat(65),
        &"A".repeat(64),
        &"g".repeat(64),
    ] {
        assert!(hex64(bad).is_err(), "{bad:?}");
    }
    assert!(shaped(&format!("tree snapshot={} path=/", "a".repeat(64))).is_ok());
    assert!(shaped("nothing").is_err() && shaped("tree snapshot=x path=/").is_err());
}

#[test]
fn the_counts_go_on_the_bus_with_the_names_of_the_protocol_and_the_kinds_with_words() {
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
    let map = counts_map(&counts);
    let mut keys: Vec<(&str, u64)> = map.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            ("bytes", 3),
            ("files", 2),
            ("folders", 1),
            ("links", 4),
            ("links_skipped", 5),
            ("names_refused", 10),
            ("special_bits_cleared", 7),
            ("specials_skipped", 6),
            ("world_write_cleared", 8),
            ("xattrs_dropped", 9),
        ]
    );
    assert_eq!(
        [Kind::File, Kind::Folder, Kind::Link, Kind::Special].map(kind_word),
        ["file", "folder", "link", "special"]
    );
}

#[test]
fn a_run_is_8_bytes_of_the_system_and_is_not_the_same_twice() {
    let (a, b) = (fresh_run().unwrap(), fresh_run().unwrap());
    assert_ne!(a, b);
}
