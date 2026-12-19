#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use sysdeck_backup_lvm::{Mount, parse_mountinfo, parse_rows, tenths};
use sysdeck_backup_snap::Tenths;

const UUID: &str = "00000000000000000000000000000000000001";

fn line(fields: [&str; 11]) -> String {
    format!("  {}\n", fields.join("|"))
}

fn good() -> [&'static str; 11] {
    [
        "vg0",
        "snap",
        UUID,
        "335544320",
        "swi-a-s---",
        "data",
        "",
        "12.50",
        "",
        "",
        "sysdeck_backup,other",
    ]
}

#[test]
fn a_row_of_lvs_becomes_typed_fields() {
    let rows = parse_rows(&line(good()), 10);
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!((row.vg.as_str(), row.lv.as_str()), ("vg0", "snap"));
    assert_eq!(row.uuid.to_string(), UUID);
    assert_eq!(row.bytes, 335_544_320);
    assert_eq!(row.origin.as_ref().map(|n| n.as_str()), Some("data"));
    assert_eq!(row.pool, None);
    assert_eq!(row.snap_percent, Tenths::new(125));
    assert_eq!(row.data_percent, None);
    assert!(row.tagged("sysdeck_backup") && row.tagged("other") && !row.tagged("sysdeck"));
    assert!(!row.invalid());
}

#[test]
fn an_invalid_snapshot_is_the_fifth_attribute() {
    let mut fields = good();
    fields[4] = "swi-I-s---";
    assert!(parse_rows(&line(fields), 1)[0].invalid());
    fields[4] = "swi-a-s-I-";
    assert!(!parse_rows(&line(fields), 1)[0].invalid());
}

#[test]
fn a_row_with_a_field_that_does_not_fit_is_skipped_and_the_others_are_kept() {
    let mut bad = Vec::new();
    for (index, value) in [
        (0, "-vg"),
        (1, "a b"),
        (2, "short"),
        (3, "12x"),
        (3, "-5"),
        (5, "-x"),
        (6, "a/b"),
        (7, "101"),
        (7, "abc"),
        (8, "-1"),
        (9, "1e1"),
    ] {
        let mut fields = good();
        fields[index] = value;
        bad.push(line(fields));
    }
    bad.push("too|few|fields\n".to_owned());
    bad.push(format!("{}|extra\n", line(good()).trim_end()));
    bad.push(line(good()));
    let rows = parse_rows(&bad.concat(), 100);
    assert_eq!(rows.len(), 1, "{rows:?}");
}

#[test]
fn only_as_many_rows_as_asked_are_kept() {
    let text = line(good()).repeat(10);
    assert_eq!(parse_rows(&text, 3).len(), 3);
    assert_eq!(parse_rows(&text, 10).len(), 10);
    assert_eq!(parse_rows(&text, 0).len(), 0);
    assert!(parse_rows("", 5).is_empty());
}

#[test]
fn a_percent_is_tenths_from_0_to_100_and_nothing_else() {
    assert_eq!(tenths("0"), Tenths::new(0));
    assert_eq!(tenths("45.35"), Tenths::new(454));
    assert_eq!(tenths("100.00"), Tenths::new(1000));
    for text in [
        "",
        "100.04",
        "100.06",
        "101",
        "-1",
        "1e2",
        "NaN",
        "inf",
        "1.2.3",
        " 5",
        "0000000000001",
    ] {
        assert_eq!(tenths(text), None, "{text:?}");
    }
}

#[test]
fn the_mount_table_gives_the_mount_point_and_the_source() {
    let text = "36 35 98:0 /root /mnt/a\\040b rw,noatime master:1 - ext4 /dev/mapper/vg0-snap rw\n\
                37 35 98:1 / /run/x ro - xfs /dev/mapper/my--vg-x--y ro,nouuid\n";
    assert_eq!(
        parse_mountinfo(text),
        [
            Mount {
                at: PathBuf::from("/mnt/a b"),
                source: "/dev/mapper/vg0-snap".into()
            },
            Mount {
                at: PathBuf::from("/run/x"),
                source: "/dev/mapper/my--vg-x--y".into()
            },
        ]
    );
}

#[test]
fn a_line_of_the_mount_table_that_is_not_one_is_skipped() {
    let text = "garbage\n\
                1 2 3:4 / /bad\\9zz rw - ext4 /dev/x rw\n\
                1 2 3:4 / /short\\04 rw - ext4 /dev/x rw\n\
                1 2 3:4 / /ok rw - ext4 /dev/ok rw\n\
                1 2 3 / rw - ext4\n";
    let mounts = parse_mountinfo(text);
    assert_eq!(mounts.len(), 1, "{mounts:?}");
    assert_eq!(mounts[0].source, "/dev/ok");
    assert_eq!(
        parse_mountinfo("1 2 3:4 / /a\\377 rw - ext4 /dev/x rw\n"),
        []
    );
}

#[test]
fn a_flood_of_lines_is_bounded_whatever_the_limit_asked() {
    let text = line(good()).repeat(20_000);
    assert_eq!(parse_rows(&text, usize::MAX).len(), 16_384);
}

#[test]
fn a_percent_of_twelve_characters_is_still_a_number() {
    assert_eq!(tenths("000000000.10"), Tenths::new(1));
    assert_eq!(tenths("0000000000.10"), None);
}
