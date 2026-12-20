//! What `zfs` prints, read strictly: what fits is read, and what does not is an error.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_zfs::{
    CanMount, MOST_LINES, MOST_OUTPUT, ParseError, holds, inspection, listing,
};

const OURS: &str = "tank/home@sysdeck-bak-20270115T080000Z-00000000000000ab";

fn dataset(values: [&str; 6]) -> String {
    let names = [
        "type",
        "guid",
        "available",
        "canmount",
        "encryption",
        "keystatus",
    ];
    names
        .iter()
        .zip(values)
        .map(|(n, v)| format!("{n}\t{v}\n"))
        .collect()
}

const PLAIN: [&str; 6] = ["filesystem", "123456789", "9000000000", "on", "off", "-"];

#[test]
fn a_dataset_is_read_with_each_property_in_its_place() {
    let found = inspection(&dataset(PLAIN)).unwrap();
    assert_eq!(
        (
            found.filesystem,
            found.guid,
            found.available,
            found.canmount
        ),
        (true, 123_456_789, 9_000_000_000, CanMount::On)
    );
    assert!(!found.encrypted && !found.key_loaded);
    let encrypted = inspection(&dataset([
        "filesystem",
        "1",
        "2",
        "noauto",
        "aes-256-gcm",
        "available",
    ]))
    .unwrap();
    assert!(encrypted.encrypted && encrypted.key_loaded);
    assert_eq!(encrypted.canmount, CanMount::Noauto);
    let locked = inspection(&dataset([
        "filesystem",
        "1",
        "2",
        "off",
        "aes-256-gcm",
        "unavailable",
    ]))
    .unwrap();
    assert!(locked.encrypted && !locked.key_loaded);
    assert_eq!(locked.canmount, CanMount::Off);
    let volume = inspection(&dataset(["volume", "1", "2", "on", "off", "-"])).unwrap();
    assert!(!volume.filesystem);
}

#[test]
fn what_is_not_exactly_what_was_asked_for_is_an_error() {
    let mut bad: Vec<String> = vec![String::new(), "type\tfilesystem\n".into()];
    for (n, value) in [
        (1, "12x"),
        (1, "-1"),
        (1, ""),
        (1, "123456789012345678901"),
        (2, "1.5"),
        (3, "yes"),
        (3, "ON"),
        (4, ""),
        (5, "available"),
        (5, "none"),
    ] {
        let mut values = PLAIN;
        values[n] = value;
        bad.push(dataset(values));
    }
    // An encrypted dataset with no word for its key, and a plain one that has one.
    bad.push(dataset(["filesystem", "1", "2", "on", "aes-256-gcm", "-"]));
    bad.push(dataset(["filesystem", "1", "2", "on", "off", "available"]));
    // Other order, an extra line, a missing tab, an extra tab.
    bad.push(dataset(PLAIN).replace("guid", "type2"));
    bad.push(format!("{}extra\tx\n", dataset(PLAIN)));
    bad.push(dataset(PLAIN).replace("type\t", "type "));
    bad.push(dataset(PLAIN).replace("filesystem", "file\tsystem"));
    for text in bad {
        assert_eq!(inspection(&text), Err(ParseError::Malformed), "{text:?}");
    }
}

#[test]
fn the_snapshots_of_ours_are_those_with_our_shape_and_our_marker() {
    let text = format!(
        "tank/home@daily\t5\t-\n{OURS}\t77\t00000000000000ab\ntank/home@sysdeck-bak-x\t6\t-\n"
    );
    let found = listing(&text).unwrap();
    assert_eq!(found.ours.len(), 1);
    assert_eq!(found.ours[0].snapshot.to_string(), OURS);
    assert_eq!(found.ours[0].guid, 77);
    assert_eq!(
        found.lookalikes, 1,
        "the one that begins like ours but is not"
    );
}

#[test]
fn a_snapshot_with_our_name_and_not_our_marker_is_a_lookalike_and_is_not_ours() {
    for marker in ["-", "00000000000000ac", "00000000000000AB", "ab", ""] {
        let text = format!("{OURS}\t77\t{marker}\n");
        let found = listing(&text).unwrap();
        assert!(found.ours.is_empty(), "{marker:?}");
        assert_eq!(found.lookalikes, 1, "{marker:?}");
    }
}

#[test]
fn a_listing_that_is_not_in_the_form_asked_is_an_error_even_if_a_line_is_not_ours() {
    for text in [
        "tank/home@daily\t5\n",
        "tank/home@daily\t5\t-\textra\n",
        "tank/home@daily\tx\t-\n",
        "tank/home\t5\t-\n",
        "tank/home@daily 5 -\n",
    ] {
        assert_eq!(listing(text), Err(ParseError::Malformed), "{text:?}");
    }
    assert_eq!(listing("").unwrap().ours.len(), 0);
}

#[test]
fn there_is_a_limit_to_what_is_read() {
    let line = "tank/a@x\t1\t-\n";
    let many = line.repeat(MOST_LINES + 1);
    assert_eq!(listing(&many), Err(ParseError::TooMuch));
    let exact = line.repeat(MOST_LINES);
    assert!(listing(&exact).is_ok());
    let big = "x".repeat(MOST_OUTPUT + 1);
    assert_eq!(listing(&big), Err(ParseError::TooMuch));
    assert_eq!(inspection(&big), Err(ParseError::TooMuch));
    assert_eq!(holds(&big), Err(ParseError::TooMuch));
    let lines = "n\tt\t1\n".repeat(MOST_LINES + 1);
    assert_eq!(holds(&lines), Err(ParseError::TooMuch));
}

#[test]
fn the_holds_are_their_tags() {
    let text = format!("{OURS}\tsysdeck-backup\t1800000000\n{OURS}\tother\t1800000001\n");
    assert_eq!(holds(&text).unwrap(), ["sysdeck-backup", "other"]);
    assert_eq!(holds("").unwrap(), Vec::<String>::new());
    assert_eq!(holds("a\tb\n"), Err(ParseError::Malformed));
    assert_eq!(holds("a\tb\tc\td\n"), Err(ParseError::Malformed));
}

#[test]
fn a_number_is_digits_and_at_most_twenty_of_them() {
    for bad in ["", "+5", "5 ", " 5", "5x", "000000000000000000001", "-0"] {
        let text = dataset(["filesystem", bad, "2", "on", "off", "-"]);
        assert_eq!(inspection(&text), Err(ParseError::Malformed), "{bad:?}");
    }
    for good in ["0", "5", "00000000000000000005", "18446744073709551615"] {
        let text = dataset(["filesystem", good, "2", "on", "off", "-"]);
        assert!(inspection(&text).is_ok(), "{good:?}");
    }
}

#[test]
fn the_limit_of_what_is_read_is_exact() {
    let line = |tag_len: usize| format!("a\t{}\tc\n", "t".repeat(tag_len));
    let exact = line(MOST_OUTPUT - 5);
    assert_eq!(exact.len(), MOST_OUTPUT);
    assert_eq!(holds(&exact).unwrap().len(), 1);
    let over = line(MOST_OUTPUT - 4);
    assert_eq!(over.len(), MOST_OUTPUT + 1);
    assert_eq!(holds(&over), Err(ParseError::TooMuch));
}

#[test]
fn a_volume_has_no_canmount_and_a_file_system_that_has_none_is_not_read() {
    // As `zfs get` printed it in the machine: a volume has `-` for `canmount`.
    let volume = inspection(&dataset(["volume", "5", "7", "-", "off", "-"])).unwrap();
    assert!(!volume.filesystem);
    assert_eq!((volume.guid, volume.available), (5, 7));
    for kind in ["filesystem", "snapshot"] {
        let found = inspection(&dataset([kind, "5", "7", "-", "off", "-"]));
        assert_eq!(
            found.is_ok(),
            kind != "filesystem",
            "{kind}: only what is not a file system may have no canmount"
        );
    }
}
