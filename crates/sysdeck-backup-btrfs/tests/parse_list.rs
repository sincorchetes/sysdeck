//! What `btrfs` printed (the listing, the room, the table of mounts), read strictly.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_backup_btrfs::{MOST_LINES, ParseError, listing, mounts_inside, show, usage};

#[test]
fn every_subvolume_is_listed_with_its_uuids_and_its_path_from_the_top() {
    let text = format!(
        "{}{}{}{}",
        listed(256, "-", HOME, "@home"),
        listed(257, "-", NESTED, "@home/nested"),
        listed(259, HOME, SNAP, &format!(".sysdeck-backup/{NAME}")),
        listed(
            300,
            "-",
            "11111111-2222-3333-4444-555555555555",
            "my vols/with space and  two"
        ),
    );
    let all = listing(&text).unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(
        (all[0].id, all[0].path.as_str(), all[0].parent.clone()),
        (256, "@home", None)
    );
    assert_eq!(all[2].parent, Some(uuid(HOME)));
    assert_eq!(all[2].received, None);
    assert_eq!(
        all[3].path, "my vols/with space and  two",
        "the path is what follows ` path `"
    );
    assert_eq!(listing("").unwrap(), vec![]);
}

#[test]
fn a_listing_with_a_line_that_is_not_one_is_an_error_and_not_a_shorter_listing() {
    let good = listed(256, "-", HOME, "@home");
    let cases = [
        "ID 256 gen 10 top level 5 path @home\n".to_owned(),
        good.replace("ID 256", "ID x"),
        good.replace("ID 256", "id 256"),
        good.replace("gen 10", "gen -1"),
        good.replace("top level 5", "top level"),
        good.replace(&format!("uuid {HOME}"), "uuid -"),
        good.replace(&format!("uuid {HOME}"), "uuid nope"),
        good.replace("parent_uuid -", "parent_uuid zz"),
        good.replace(" path @home", " path "),
        good.replace(" path @home", ""),
        format!("{good}garbage\n"),
    ];
    for (n, text) in cases.iter().enumerate() {
        assert_eq!(listing(text), Err(ParseError::Malformed), "case {n}");
    }
    let many = good.repeat(MOST_LINES + 1);
    assert_eq!(listing(&many), Err(ParseError::TooMuch));
    assert_eq!(listing(&good.repeat(MOST_LINES)).unwrap().len(), MOST_LINES);
}

#[test]
fn the_room_is_read_from_usage_with_metadata_of_every_profile_together() {
    let found = usage(USAGE).unwrap();
    assert_eq!(found.missing, 0);
    assert_eq!(found.unallocated, 815_398_912);
    assert_eq!(found.free, 474_808_320);
    assert_eq!(found.metadata_free, 53_673_984 - 212_992);
    let two = USAGE.replace(
        "System,RAID1:",
        "Metadata,single: Size:1000, Used:600 (60.00%)\n   /dev/vdb 1000\n\nSystem,RAID1:",
    );
    assert_eq!(
        usage(&two).unwrap().metadata_free,
        53_673_984 - 212_992 + 400
    );
    let degraded = USAGE.replace(
        "Device missing:                              0",
        "Device missing:                      536870912",
    );
    assert_eq!(usage(&degraded).unwrap().missing, 536_870_912);
}

#[test]
fn a_usage_that_is_not_in_the_form_asked_is_an_error() {
    let cases = [
        String::new(),
        USAGE.replace("    Device missing:                              0\n", ""),
        USAGE.replace("Device unallocated:", "Device unallocatd:"),
        USAGE.replace("    Free (estimated):                    474808320      (min: 474808320)\n", ""),
        USAGE.replace("Free (estimated):                    474808320", "Free (estimated):                    -5"),
        USAGE.replace("Device missing:                              0", "Device missing:                              x"),
        USAGE.replace("Metadata,RAID1: Size:53673984, Used:212992 (0.40%)", "Metadata,RAID1: Size:x, Used:1"),
        USAGE.replace("Metadata,RAID1: Size:53673984, Used:212992 (0.40%)", "Metadata,RAID1 big"),
        USAGE.replace("Metadata,RAID1: Size:53673984, Used:212992 (0.40%)\n   /dev/vdb       53673984\n   /dev/vdc       53673984\n\n", ""),
    ];
    for (n, text) in cases.iter().enumerate() {
        assert_eq!(usage(text), Err(ParseError::Malformed), "case {n}");
    }
    let overflow = format!("{USAGE}Metadata,single: Size:18446744073709551615, Used:1 (0.00%)\n");
    assert_eq!(
        usage(&overflow),
        Err(ParseError::Malformed),
        "the sum does not wrap"
    );
}

#[test]
fn another_btrfs_inside_the_place_of_a_subvolume_is_counted_and_nothing_else_is() {
    let top = format!("{RUN_DIR}/00000000000000ab-top");
    let inside = |extra: &str| mounts_inside(&table(extra), &top, "@home", RUN_DIR).unwrap();
    assert_eq!(inside(""), 0);
    // A nested subvolume of the same file system, and another file system, mounted below /home.
    let sub = "61 60 0:56 /@home/docker /home/docker rw - btrfs /dev/vdb rw,subvolid=300\n";
    let other = "62 60 0:57 / /home/ext rw - btrfs /dev/vdz rw\n";
    assert_eq!(inside(sub), 1);
    assert_eq!(inside(&format!("{sub}{other}")), 2);
    // What is not Btrfs is not a hole of a snapshot of a subvolume, and neither is a place that only
    // begins with the same letters.
    let tmp = "63 60 0:58 / /home/tmp rw - tmpfs tmpfs rw\n";
    let like = "64 60 0:59 / /homework rw - btrfs /dev/vdb rw\n";
    assert_eq!(inside(&format!("{tmp}{like}")), 0);
    // Nor our own mounts.
    let ours = format!("65 62 0:60 / {RUN_DIR}/00000000000000cd rw - btrfs /dev/vdb rw\n");
    assert_eq!(inside(&ours), 0);
    // A subvolume that is mounted nowhere has nothing inside.
    assert_eq!(
        mounts_inside(&table(sub), &top, "@other", RUN_DIR).unwrap(),
        0
    );
}

#[test]
fn the_table_is_read_with_its_escapes_and_a_table_that_is_wrong_is_an_error() {
    let top = format!("{RUN_DIR}/00000000000000ab-top");
    // `\040` is a space: a mount in a folder of a place with a space is inside it.
    let spaced = "60 62 0:55 /@home /my\\040home rw - btrfs /dev/vdb rw\n61 60 0:56 / /my\\040home/sub rw - btrfs /dev/vdz rw\n";
    let mine = format!(
        "{}{spaced}",
        table("").replace("0:55 /@home /home", "0:99 /@x /x")
    );
    assert_eq!(mounts_inside(&mine, &top, "@home", RUN_DIR), Ok(1));
    assert_eq!(
        mounts_inside("garbage\n", &top, "@home", RUN_DIR),
        Err(ParseError::Malformed)
    );
    assert_eq!(
        mounts_inside("", &top, "@home", RUN_DIR),
        Err(ParseError::Malformed),
        "the top level is not mounted: the table cannot say"
    );
    let long = table("").repeat(MOST_LINES);
    assert_eq!(
        mounts_inside(&long, &top, "@home", RUN_DIR),
        Err(ParseError::TooMuch)
    );
}

#[test]
fn the_most_lines_are_read_and_one_more_is_not_in_every_reader() {
    let top = format!("{RUN_DIR}/00000000000000ab-top");
    let first = format!("58 62 0:54 / {top} rw - btrfs /dev/vdb rw\n");
    let filler = "1 0 0:1 / /m rw - tmpfs t rw\n";
    let exactly = format!("{first}{}", filler.repeat(MOST_LINES - 1));
    assert_eq!(mounts_inside(&exactly, &top, "@home", RUN_DIR), Ok(0));
    let one_more = format!("{exactly}{filler}");
    assert_eq!(
        mounts_inside(&one_more, &top, "@home", RUN_DIR),
        Err(ParseError::TooMuch)
    );
    let rest = SHOW_HOME.lines().count() - 1;
    let fits = format!("{SHOW_HOME}{}", "        x: y\n".repeat(MOST_LINES - rest));
    assert!(show(&fits).is_ok());
    let over = format!("{fits}        x: y\n");
    assert_eq!(show(&over), Err(ParseError::TooMuch));
    let rows = USAGE.lines().count();
    let usage_fits = format!("{USAGE}{}", "x\n".repeat(MOST_LINES - rows));
    assert!(usage(&usage_fits).is_ok());
    assert_eq!(usage(&format!("{usage_fits}x\n")), Err(ParseError::TooMuch));
}
#[test]
fn the_top_mount_is_a_btrfs_at_that_place_and_nothing_else_stands_for_it() {
    let top = format!("{RUN_DIR}/00000000000000ab-top");
    let not_btrfs = format!("58 62 0:54 / {top} rw - ext4 /dev/vdb rw\n");
    assert_eq!(
        mounts_inside(&not_btrfs, &top, "@home", RUN_DIR),
        Err(ParseError::Malformed)
    );
    let elsewhere = "58 62 0:54 / /somewhere/else rw - btrfs /dev/vdb rw\n";
    assert_eq!(
        mounts_inside(elsewhere, &top, "@home", RUN_DIR),
        Err(ParseError::Malformed)
    );
}

#[test]
fn our_own_folder_and_a_mount_at_the_very_place_are_not_inside() {
    let top = format!("{RUN_DIR}/00000000000000ab-top");
    let at = |extra: &str| mounts_inside(&format!("{}{extra}", table("")), &top, "@home", RUN_DIR);
    let run_dir_itself = "70 62 0:60 / /home/run rw - btrfs /dev/vdb rw\n";
    // The folder of the runs is inside the home of this machine: what is mounted at it is not counted,
    // nor is anything under it.
    let inside_home = |run_dir: &str, extra: &str| {
        mounts_inside(&format!("{}{extra}", table("")), &top, "@home", run_dir)
    };
    assert_eq!(inside_home("/home/run", run_dir_itself), Ok(0));
    assert_eq!(
        inside_home(
            "/home/run",
            "71 62 0:61 / /home/run/00000000000000ab rw - btrfs /dev/vdb rw\n"
        ),
        Ok(0)
    );
    assert_eq!(
        inside_home(
            "/home/run",
            "72 62 0:62 / /home/runx rw - btrfs /dev/vdb rw\n"
        ),
        Ok(1),
        "a name that only begins like the folder"
    );
    // The same place mounted twice (stacked) is not inside itself.
    assert_eq!(
        at("73 62 0:63 /@home /home rw - btrfs /dev/vdb rw\n"),
        Ok(0)
    );
    assert_eq!(
        at("74 62 0:64 /@home /home/x rw - btrfs /dev/vdb rw\n"),
        Ok(1)
    );
}
