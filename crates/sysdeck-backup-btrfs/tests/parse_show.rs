//! What `btrfs` printed (one subvolume), read strictly. The texts are those of the machine (`common`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_backup_btrfs::{Flags, MOST_LINES, MOST_OUTPUT, ParseError, listing, show};

#[test]
fn a_subvolume_is_read_with_each_field_in_its_place() {
    let home = show(SHOW_HOME).unwrap();
    assert_eq!(home.path, "@home");
    assert_eq!((home.uuid, home.parent, home.id), (uuid(HOME), None, 256));
    assert_eq!((home.flags, home.quota), (Flags::None, false));
    let snap = show(&show_snapshot(HOME, "readonly", 259, SNAP)).unwrap();
    assert_eq!(snap.path, format!(".sysdeck-backup/{NAME}"));
    assert_eq!(snap.parent, Some(uuid(HOME)));
    assert_eq!(
        (snap.id, snap.flags, snap.uuid),
        (259, Flags::ReadOnly, uuid(SNAP))
    );
}

#[test]
fn a_quota_group_and_the_snapshots_of_others_are_read_for_what_they_are() {
    let with_quota = SHOW_HOME.replace(
        "        Quota group:            n/a\n",
        "        Quota group:            0/256\n          Limit referenced:     -\n          Usage exclusive:      16.00KiB\n",
    );
    assert!(show(&with_quota).unwrap().quota);
    // The paths of other subvolumes are under `Snapshot(s):` and are anybody's text: one that looks
    // like a field of ours is not one.
    let hostile = SHOW_HOME.replace(
        "        Snapshot(s):\n",
        "        Snapshot(s):\n                                UUID: 00000000-0000-0000-0000-000000000000\n                                Flags: readonly\n                                Subvolume ID: 7\n                                Quota group: 0/1\n",
    );
    let read = show(&hostile).unwrap();
    assert_eq!(
        (read.uuid, read.id, read.flags, read.quota),
        (uuid(HOME), 256, Flags::None, false)
    );
}

#[test]
fn a_show_that_is_not_in_the_form_asked_is_an_error_and_never_a_guess() {
    let ok = show_snapshot(HOME, "readonly", 259, SNAP);
    let cases = [
        String::new(),
        "\n".to_owned(),
        "        Name: x\n".to_owned(),
        ok.replace(&format!("        Name:                   {NAME}\n"), ""),
        ok.replace(
            "        Name:                   sysdeck",
            "        Name:                   other",
        ),
        ok.replace(
            &format!("UUID:                   {SNAP}"),
            "UUID:                   not-a-uuid",
        ),
        ok.replace(
            &format!("UUID:                   {SNAP}"),
            &format!("UUID:                   {}", SNAP.to_uppercase()),
        ),
        ok.replace("Subvolume ID:           259", "Subvolume ID:           -1"),
        ok.replace("Subvolume ID:           259", "Subvolume ID:           x"),
        ok.replace(
            "Flags:                  readonly",
            "Flags:                  readonly,other",
        ),
        ok.replace(
            "Flags:                  readonly",
            "Flags:                  weird",
        ),
        ok.replace("Parent UUID:            ", "Parent UUID:            zz"),
        ok.replace("        Quota group:            n/a\n", ""),
        ok.replace("        Subvolume ID:           259\n", ""),
        ok.replace("        Flags:                  readonly\n", ""),
    ];
    for (n, text) in cases.iter().enumerate() {
        assert_eq!(show(text), Err(ParseError::Malformed), "case {n}");
    }
}

#[test]
fn a_show_that_is_too_long_is_refused_before_it_is_read() {
    let long = format!("{SHOW_HOME}{}", "        x: y\n".repeat(MOST_LINES));
    assert_eq!(show(&long), Err(ParseError::TooMuch));
    let huge = format!("{SHOW_HOME}{}", " ".repeat(MOST_OUTPUT));
    assert_eq!(show(&huge), Err(ParseError::TooMuch));
}

#[test]
fn a_number_is_digits_and_fits_in_what_it_is_for() {
    let line = |id: &str| {
        format!("ID {id} gen 1 top level 5 parent_uuid - received_uuid - uuid {HOME} path @home\n")
    };
    assert_eq!(
        listing(&line("18446744073709551615")).unwrap()[0].id,
        u64::MAX
    );
    for bad in [
        "18446744073709551616",
        "99999999999999999999",
        "100000000000000000000",
        "1x",
        "+1",
        "-1",
        " ",
    ] {
        assert_eq!(listing(&line(bad)), Err(ParseError::Malformed), "{bad}");
    }
    let show_id = |value: &str| {
        SHOW_HOME.replace(
            "Subvolume ID:           256",
            &format!("Subvolume ID:           {value}"),
        )
    };
    assert_eq!(
        show(&show_id("")),
        Err(ParseError::Malformed),
        "empty is not a number"
    );
    assert_eq!(show(&show_id("18446744073709551615")).unwrap().id, u64::MAX);
    assert_eq!(
        show(&show_id("18446744073709551616")),
        Err(ParseError::Malformed)
    );
    assert_eq!(
        show(&show_id("100000000000000000000")),
        Err(ParseError::Malformed)
    );
}

#[test]
fn exactly_the_most_bytes_are_read_and_one_more_is_not() {
    let pad = MOST_OUTPUT - SHOW_HOME.len() - "        x: \n".len();
    let exactly = format!("{SHOW_HOME}        x: {}\n", "y".repeat(pad));
    assert_eq!(exactly.len(), MOST_OUTPUT);
    assert!(show(&exactly).is_ok());
    let over = format!("{SHOW_HOME}        x: {}\n", "y".repeat(pad + 1));
    assert_eq!(show(&over), Err(ParseError::TooMuch));
    let listing_pad = format!(
        "{}{}",
        listed(256, "-", HOME, "@home"),
        "x".repeat(MOST_OUTPUT)
    );
    assert_eq!(listing(&listing_pad), Err(ParseError::TooMuch));
}

#[test]
fn a_subvolume_without_a_path_or_a_name_is_not_read() {
    assert_eq!(
        show(&SHOW_HOME.replace("@home\n        Name:", "\n        Name:")),
        Err(ParseError::Malformed)
    );
    assert_eq!(
        show(
            &SHOW_HOME
                .replacen("@home", "", 1)
                .replace("Name:                   @home", "Name:                   ")
        ),
        Err(ParseError::Malformed),
        "an empty path and an empty name are not the same path"
    );
    let top_level = SHOW_HOME.replacen("@home\n", "/\n", 1);
    assert_eq!(
        show(&top_level).unwrap().path,
        "/",
        "the top level has the path /"
    );
}

#[test]
fn the_file_system_is_read_from_the_first_line_and_a_label_cannot_say_another() {
    use sysdeck_backup_btrfs::fs_uuid;
    let shown = "Label: none  uuid: d850e6f5-459f-44da-b3be-9a0168fd2c10\n\tTotal devices 2 FS bytes used 224.00KiB\n";
    assert_eq!(fs_uuid(shown).unwrap().as_str(), FS);
    let named = format!("Label: 'uuid: {NESTED}  uuid: {NESTED}'  uuid: {FS}\n");
    assert_eq!(
        fs_uuid(&named).unwrap().as_str(),
        FS,
        "the last one, at the end of the line"
    );
    for bad in [
        "",
        "\n",
        "uuid: d850e6f5-459f-44da-b3be-9a0168fd2c10\n",
        "Label: none uuid: d850e6f5-459f-44da-b3be-9a0168fd2c10\n",
        "Label: none  uuid: D850E6F5-459F-44DA-B3BE-9A0168FD2C10\n",
        "Label: none  uuid: d850e6f5-459f-44da-b3be-9a0168fd2c10 extra\n",
        "Label: none  uuid: \n",
        "\tLabel: none  uuid: d850e6f5-459f-44da-b3be-9a0168fd2c10\n",
        "Total devices 2\nLabel: none  uuid: d850e6f5-459f-44da-b3be-9a0168fd2c10\n",
    ] {
        assert_eq!(fs_uuid(bad), Err(ParseError::Malformed), "{bad:?}");
    }
    assert_eq!(
        fs_uuid(&" ".repeat(MOST_OUTPUT + 1)),
        Err(ParseError::TooMuch)
    );
}
