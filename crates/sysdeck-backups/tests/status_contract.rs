//! What `Status` of the service says and what the panel reads of it: the lines are made by the
//! calendar of the service (`sysdeck_backupd::calendar`) from real records and a real profile, and
//! the panel has to read **the same thing** that `due`, `late` and `standing` decide. A change of the
//! format on either side breaks here.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;

use sysdeck_backup_snap::{LvmName, Source, VolumeList};
use sysdeck_backup_state::{
    Due, Late, Outcome, Profile, VolumeState, due, late, standing, write, write_of,
};
use sysdeck_backupd::calendar::lines;
use sysdeck_backups::{Next, Standing, parse_status};
use sysdeck_testutil::TempDir;

const NOW: u64 = 1_800_000_000;
const HOUR: u64 = 3600;

fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

/// What the service says for `volumes`, as it says it: the list, the calendar and the runs.
fn said(volumes: &str, history: &TempDir, profile: &std::path::Path) -> Vec<String> {
    let list = VolumeList::parse(volumes).unwrap();
    let mut said: Vec<String> = list
        .iter()
        .map(|(vg, lv)| format!("volume {vg}/{lv}"))
        .collect();
    said.extend(lines(&list, history.path(), profile, NOW));
    said
}

fn state(ok: Option<u64>, failed: Option<u64>, last: Option<(u64, Outcome)>) -> VolumeState {
    VolumeState {
        ok,
        failed,
        last,
        since: Some(NOW - 100 * HOUR),
    }
}

#[test]
fn the_panel_reads_what_the_calendar_decides_for_every_way_a_volume_can_stand() {
    let history = TempDir::new("history");
    let nowhere = history.path().join("no-profile");
    let profile = Profile::default();
    let cases = [
        ("a", state(None, None, None)),
        (
            "b",
            state(Some(NOW - HOUR), None, Some((NOW - HOUR, Outcome::Done))),
        ),
        (
            "c",
            state(
                Some(NOW - 60 * HOUR),
                None,
                Some((NOW - HOUR, Outcome::Offline)),
            ),
        ),
        (
            "d",
            state(
                Some(NOW - 5 * HOUR),
                Some(NOW - HOUR),
                Some((NOW - HOUR, Outcome::Failed)),
            ),
        ),
        (
            "e",
            state(None, Some(NOW - 100), Some((NOW - 100, Outcome::Wrong))),
        ),
        (
            "f",
            state(Some(NOW - 30 * HOUR), None, Some((NOW - 10, Outcome::Busy))),
        ),
    ];
    let mut names = String::new();
    for (volume, record) in &cases {
        names.push_str(&format!("vg0/{volume}\n"));
        write(history.path(), &name("vg0"), &name(volume), record).unwrap();
    }
    let report = parse_status(&said(&names, &history, &nowhere));
    assert_eq!((report.ignored, report.truncated), (0, false), "{report:?}");
    assert_eq!(report.rows.len(), cases.len());
    for ((volume, record), row) in cases.iter().zip(&report.rows) {
        let calendar = row
            .calendar
            .unwrap_or_else(|| panic!("{volume}: no calendar"));
        assert_eq!(row.name, format!("vg0/{volume}"));
        assert_eq!(
            calendar.standing,
            Standing::from_word(standing(record).word()),
            "{volume}: the state"
        );
        let expected_late = match late(NOW, record, &profile) {
            Late::No => None,
            Late::Yes { for_seconds } => Some(for_seconds),
        };
        assert_eq!(calendar.late, expected_late, "{volume}: late");
        let expected_next = match due(NOW, record, &profile) {
            Due::Yes => Next::Now,
            Due::NotYet { in_seconds } => Next::In(in_seconds),
        };
        assert_eq!(calendar.next, Some(expected_next), "{volume}: next");
        assert_eq!(calendar.ok, record.ok, "{volume}: ok");
        assert_eq!(calendar.failed, record.failed, "{volume}: failed");
        assert_eq!(
            calendar.last,
            record.last.map(|(at, _)| at),
            "{volume}: last"
        );
    }
}

#[test]
fn offline_pin_error_and_late_at_once_each_arrive_as_themselves() {
    let history = TempDir::new("history");
    write(
        history.path(),
        &name("vg"),
        &name("away"),
        &state(
            Some(NOW - 200 * HOUR),
            None,
            Some((NOW - HOUR, Outcome::Offline)),
        ),
    )
    .unwrap();
    write(
        history.path(),
        &name("vg"),
        &name("wrong"),
        &state(None, Some(NOW - HOUR), Some((NOW - HOUR, Outcome::Wrong))),
    )
    .unwrap();
    let report = parse_status(&said(
        "vg/away\nvg/wrong\n",
        &history,
        &history.path().join("p"),
    ));
    let away = report.rows[0].calendar.unwrap();
    assert_eq!(away.standing, Standing::Offline);
    assert!(away.late.is_some(), "a disk away for days is late as well");
    assert_eq!(
        report.rows[1].calendar.unwrap().standing,
        Standing::PinError
    );
}

#[test]
fn a_record_that_cannot_be_read_is_one_row_and_the_others_are_read() {
    let history = TempDir::new("history");
    fs::write(history.path().join("vg~broken"), "garbage garbage").unwrap();
    write(
        history.path(),
        &name("vg"),
        &name("fine"),
        &state(Some(NOW - HOUR), None, Some((NOW - HOUR, Outcome::Done))),
    )
    .unwrap();
    let report = parse_status(&said(
        "vg/broken\nvg/fine\n",
        &history,
        &history.path().join("p"),
    ));
    assert_eq!(
        report.rows[0].calendar.unwrap().standing,
        Standing::Unreadable
    );
    assert_eq!(report.rows[1].calendar.unwrap().standing, Standing::Current);
    assert_eq!(report.ignored, 0);
}

#[test]
fn a_profile_that_cannot_be_used_arrives_as_that() {
    let history = TempDir::new("history");
    let profile = history.path().join("profile");
    fs::write(&profile, "interval = a lot\n").unwrap();
    let report = parse_status(&said("vg/a\n", &history, &profile));
    assert!(report.profile_unavailable);
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].calendar, None);
    assert_eq!(report.ignored, 0);
}

#[test]
fn the_panel_reads_a_list_with_volumes_and_datasets_as_the_calendar_says_it() {
    let history = TempDir::new("history-zfs");
    let none = history.path().join("no-profile");
    let tank = Source::parse("zfs:tank/home").unwrap();
    write_of(
        history.path(),
        &tank,
        &state(
            Some(NOW - 60 * HOUR),
            None,
            Some((NOW - HOUR, Outcome::Offline)),
        ),
    )
    .unwrap();
    let list = VolumeList::parse_sources("vg0/a\nzfs:tank/home /home\nzfs:tank\n").unwrap();
    let mut said: Vec<String> = list.sources().map(|s| format!("volume {s}")).collect();
    said.extend(lines(&list, history.path(), &none, NOW));
    let report = parse_status(&said);
    assert_eq!((report.ignored, report.rows.len()), (0, 3), "{said:?}");
    let names: Vec<&str> = report.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["vg0/a", "zfs:tank/home", "zfs:tank"]);
    let home = report.rows[1].calendar.unwrap();
    assert_eq!(home.standing, Standing::Offline);
    assert!(
        home.late.is_some(),
        "away for days and late at once, as a volume is"
    );
    assert_eq!(report.rows[2].calendar.unwrap().standing, Standing::New);
}

#[test]
fn the_panel_reads_a_subvolume_as_a_row_with_the_calendar_of_its_own() {
    let history = TempDir::new("history-btrfs");
    let none = history.path().join("no-profile");
    let uuid = "3b2c7e0a-91d4-4f6b-8a15-0c9e7d2f4b61";
    let home = Source::parse(&format!("btrfs:{uuid}/@home")).unwrap();
    write_of(
        history.path(),
        &home,
        &state(Some(NOW - HOUR), None, Some((NOW - HOUR, Outcome::Done))),
    )
    .unwrap();
    let list = VolumeList::parse_all(&format!(
        "vg0/a\nbtrfs:{uuid}/@home /home\nbtrfs:{uuid}/@/var\n"
    ))
    .unwrap();
    let mut said: Vec<String> = list.sources().map(|s| format!("volume {s}")).collect();
    said.extend(lines(&list, history.path(), &none, NOW));
    let report = parse_status(&said);
    assert_eq!((report.ignored, report.rows.len()), (0, 3), "{said:?}");
    let names: Vec<&str> = report.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "vg0/a".to_owned(),
            format!("btrfs:{uuid}/@home"),
            format!("btrfs:{uuid}/@/var")
        ]
    );
    assert_eq!(report.rows[1].calendar.unwrap().standing, Standing::Current);
    assert_eq!(report.rows[2].calendar.unwrap().standing, Standing::New);
}
