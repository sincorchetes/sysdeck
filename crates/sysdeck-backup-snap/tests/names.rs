#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::*;

#[test]
fn the_name_of_a_snapshot_has_the_time_in_utc_and_the_run() {
    let run = RunId::new(0xab);
    let name = SnapshotName::new(1_800_000_000, run).unwrap();
    assert_eq!(
        name.as_str(),
        "sysdeck-bak-20270115T080000Z-00000000000000ab"
    );
    assert_eq!(
        SnapshotName::new(0, run).unwrap().as_str(),
        "sysdeck-bak-19700101T000000Z-00000000000000ab"
    );
    // A leap day, the last second of a day, and the turn of a year.
    let leap = SnapshotName::new(1_709_251_199, run).unwrap();
    assert_eq!(
        leap.as_str(),
        "sysdeck-bak-20240229T235959Z-00000000000000ab"
    );
    let turn = SnapshotName::new(1_735_689_600, run).unwrap();
    assert_eq!(
        turn.as_str(),
        "sysdeck-bak-20250101T000000Z-00000000000000ab"
    );
    let december = SnapshotName::new(1_735_689_599, run).unwrap();
    assert_eq!(
        december.as_str(),
        "sysdeck-bak-20241231T235959Z-00000000000000ab"
    );
}

fn is_leap(year: u64) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in(year: u64, month: u64) -> u64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Every day from 1970 to the year 9999, against a calendar that adds one day at a time, with a
/// time of day that has no digit in common between hour, minute and second.
#[test]
fn every_day_of_the_calendar_and_the_time_of_day_are_right() {
    let run = RunId::new(1);
    let (mut year, mut month, mut day) = (1970, 1, 1);
    let mut days = 0;
    loop {
        let seconds = days * 86_400 + 12 * 3600 + 34 * 60 + 56;
        let want = format!("sysdeck-bak-{year:04}{month:02}{day:02}T123456Z-0000000000000001");
        assert_eq!(
            SnapshotName::new(seconds, run).unwrap().as_str(),
            want,
            "day {days}"
        );
        if (year, month, day) == (9999, 12, 31) {
            break;
        }
        days += 1;
        day += 1;
        if day > days_in(year, month) {
            (day, month) = (1, month + 1);
        }
        if month > 12 {
            (month, year) = (1, year + 1);
        }
    }
}

#[test]
fn a_time_past_the_year_9999_is_refused() {
    let run = RunId::new(1);
    assert!(SnapshotName::new(253_402_300_799, run).is_ok());
    assert!(SnapshotName::new(253_402_300_800, run).is_err());
}

#[test]
fn only_the_exact_shape_is_a_name_of_ours() {
    let good = "sysdeck-bak-20270115T080000Z-00000000000000ab";
    let parsed = SnapshotName::parse(good).unwrap();
    assert_eq!(parsed.run(), RunId::new(0xab));
    assert_eq!(parsed.to_string(), good);
    let bad = [
        "",
        "sysdeck-bak-",
        "data",
        "sysdeck-bak-20270115T080000Z-00000000000000a",
        "sysdeck-bak-20270115T080000Z-00000000000000abc",
        "sysdeck-bak-20270115T080000Z-00000000000000AB",
        "sysdeck-bak-20270115T080000Z-000000000000000g",
        "sysdeck-bak-20270115T080000Z_00000000000000ab",
        "sysdeck-bak-20270115 080000Z-00000000000000ab",
        "sysdeck-bak-20270115T080000-00000000000000ab",
        "sysdeck-bak-2027011xT080000Z-00000000000000ab",
        "sysdeck-bak-20270115T08000xZ-00000000000000ab",
        "sysdeck-bak-20270115T080000Z-00000000000000ab-x",
        "xsysdeck-bak-20270115T080000Z-00000000000000ab",
        "sysdeck-bak-20270115T080000Zx-00000000000000ab",
    ];
    for text in bad {
        assert!(SnapshotName::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_run_id_is_16_lowercase_hex_digits() {
    assert_eq!(RunId::new(255).to_string(), "00000000000000ff");
    assert_eq!(RunId::parse("00000000000000ff").unwrap(), RunId::new(255));
    assert_eq!(
        RunId::parse("ffffffffffffffff").unwrap(),
        RunId::new(u64::MAX)
    );
    for text in [
        "",
        "ff",
        "+0000000000000ff",
        "00000000000000FF",
        "000000000000000g",
        "00000000000000000",
    ] {
        assert!(RunId::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn lvm_names_are_bounded_and_cannot_be_an_option_or_a_path() {
    assert!(LvmName::new("vg0").is_ok());
    assert!(LvmName::new("a+b_c.d-e").is_ok());
    assert!(LvmName::new(&"a".repeat(128)).is_ok());
    assert!(LvmName::new(&"a".repeat(129)).is_err());
    for text in ["", "-rf", ".", "..", "a/b", "a b", "a;b", "é", "a\0b"] {
        assert!(LvmName::new(text).is_err(), "{text:?}");
    }
    assert!(LvmName::new("a-").is_ok());
    assert!(LvmName::new("..a").is_ok());
    assert_eq!(LvmName::new("vg0").unwrap().to_string(), "vg0");
}

#[test]
fn an_lv_uuid_is_38_letters_digits_and_dashes() {
    let good = "AbCdEf-1234-5678-9abc-def0-1234-56789a";
    assert_eq!(good.len(), 38);
    assert_eq!(LvUuid::new(good).unwrap().to_string(), good);
    assert!(LvUuid::new(&good[1..]).is_err());
    assert!(LvUuid::new(&format!("{good}x")).is_err());
    assert!(LvUuid::new(&good.replace('1', "/")).is_err());
}

#[test]
fn a_snapshot_is_mounted_read_only_and_never_trusted() {
    assert_eq!(
        mount_options(FsKind::Xfs),
        "ro,nouuid,norecovery,nosuid,nodev,noexec"
    );
    assert_eq!(mount_options(FsKind::Ext4), "ro,noload,nosuid,nodev,noexec");
}
