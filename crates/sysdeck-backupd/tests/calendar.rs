//! What `Status` says of the calendar, from real records and a real profile.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::{LvmName, VolumeList};
use sysdeck_backup_state::{Outcome, Profile, VolumeState, record};
use sysdeck_backupd::calendar::{line, lines};
use sysdeck_backupd::runs::{Local, Runs};
use sysdeck_testutil::TempDir;

const H: u64 = 3600;
const NOW: u64 = 1_800_000_000;

fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

fn said(state: &VolumeState) -> String {
    line(&name("vg0"), &name("data"), state, &Profile::default(), NOW)
}

fn after(ago: u64, outcome: Outcome) -> VolumeState {
    VolumeState::default().after(NOW - ago, outcome)
}

#[test]
fn a_volume_nothing_has_seen_is_new_and_due_and_not_late() {
    assert_eq!(
        said(&VolumeState::default()),
        "calendar vg0/data state=new late=no ok=- failed=- last=- next=now"
    );
}

#[test]
fn a_good_copy_says_when_the_next_is_due() {
    assert_eq!(
        said(&after(2 * H, Outcome::Done)),
        format!(
            "calendar vg0/data state=current late=no ok={0} failed=- last={0} next={1}",
            NOW - 2 * H,
            22 * H
        )
    );
}

#[test]
fn a_disk_that_is_away_and_another_repository_are_never_the_same_word() {
    let away = said(&after(H, Outcome::Offline));
    let wrong = said(&after(H, Outcome::Wrong));
    assert!(
        away.contains("state=offline") && away.contains("failed=-"),
        "{away}"
    );
    assert!(
        away.ends_with("next=now"),
        "away holds nothing back: {away}"
    );
    assert!(wrong.contains("state=pin-error"), "{wrong}");
    assert!(wrong.contains(&format!("failed={}", NOW - H)), "{wrong}");
    assert!(
        wrong.ends_with(&format!("next={}", 5 * H)),
        "held for the retry: {wrong}"
    );
    assert!(said(&after(H, Outcome::Failed)).contains("state=failing"));
    assert!(said(&after(H, Outcome::Busy)).contains("state=busy"));
}

#[test]
fn late_is_shown_apart_from_how_the_last_attempt_ended() {
    // The last good copy 60 hours ago, 12 over the 48 allowed; the disk is away right now.
    let state = after(60 * H, Outcome::Done).after(NOW - H, Outcome::Offline);
    let text = said(&state);
    assert!(text.contains("state=offline"), "{text}");
    assert!(text.contains(&format!("late={}", 12 * H)), "{text}");
    let early = said(&after(47 * H, Outcome::Done).after(NOW - H, Outcome::Offline));
    assert!(
        early.contains("late=no"),
        "not late until past the age: {early}"
    );
}

#[test]
fn each_volume_of_the_list_has_a_line_a_damaged_record_is_said_and_a_bad_profile_is_said_once() {
    let dir = TempDir::new("calendar");
    let history = dir.path().join("history");
    std::fs::create_dir(&history).unwrap();
    let profile = dir.path().join("profile");
    let volumes = VolumeList::parse("vg0/a /a\nvg0/b /b\nvg0/c /c\n").unwrap();
    record(&history, &name("vg0"), &name("a"), NOW - H, Outcome::Done).unwrap();
    std::fs::write(history.join("vg0~b"), "not a record").unwrap();
    let all = lines(&volumes, &history, &profile, NOW);
    assert_eq!(all.len(), 3);
    assert!(
        all[0].starts_with("calendar vg0/a state=current"),
        "{all:?}"
    );
    assert_eq!(all[1], "calendar vg0/b state=unreadable");
    assert!(all[2].starts_with("calendar vg0/c state=new"), "{all:?}");
    std::fs::write(&profile, "interval_hours=0\n").unwrap();
    assert_eq!(
        lines(&volumes, &history, &profile, NOW),
        ["calendar unavailable profile"]
    );
}

#[test]
fn a_profile_changes_what_is_shown_and_the_service_reads_it_from_its_file() {
    let dir = TempDir::new("calendar-local");
    let at = |p: &str| dir.path().join(p);
    let mut paths = sysdeck_backup_cycle::Paths::system();
    paths.volumes = at("volumes");
    paths.history = at("history");
    std::fs::create_dir(&paths.history).unwrap();
    std::fs::write(&paths.volumes, "vg0/data /data\n").unwrap();
    std::fs::write(at("profile"), "interval_hours=168\n").unwrap();
    record(
        &paths.history,
        &name("vg0"),
        &name("data"),
        now(),
        Outcome::Done,
    )
    .unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let all = rt.block_on(async {
        Local::new(paths.clone())
            .with_profile(at("profile"))
            .with_maintained(at("maintained"))
            .with_pinned(at("pin"))
            .calendar()
            .await
    });
    // The source, and after it the one line of the maintenance (nothing left and nothing pinned here).
    assert_eq!(all.len(), 2);
    assert!(
        all[0].contains("state=current") && all[0].contains("next=60"),
        "{all:?}"
    );
    assert_eq!(all[1], "maintenance state=none at=- check=- restore=-");
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

mod datasets {
    use super::*;
    use sysdeck_backup_snap::Source;
    use sysdeck_backup_state::record_of;
    use sysdeck_backupd::calendar::line_of;

    #[test]
    fn a_dataset_is_said_with_its_prefix_and_the_same_words_as_a_volume() {
        let source = Source::parse("zfs:tank/home").unwrap();
        let state = after(2 * H, Outcome::Done);
        let said = line_of(&source, &state, &Profile::default(), NOW);
        assert_eq!(
            said,
            format!(
                "calendar zfs:tank/home state=current late=no ok={0} failed=- last={0} next={1}",
                NOW - 2 * H,
                22 * H
            )
        );
        let volume = line_of(
            &Source::parse("vg0/data").unwrap(),
            &state,
            &Profile::default(),
            NOW,
        );
        assert_eq!(
            volume,
            super::said(&state),
            "a volume is said as it always was"
        );
    }

    #[test]
    fn the_calendar_of_a_list_with_datasets_has_a_line_for_each_in_order() {
        let history = TempDir::new("calendar-zfs");
        let list = VolumeList::parse_sources("vg0/data\nzfs:tank/home /home\nzfs:tank\n").unwrap();
        record_of(
            history.path(),
            &Source::parse("zfs:tank/home").unwrap(),
            NOW - H,
            Outcome::Done,
        )
        .unwrap();
        std::fs::write(history.path().join("zfs=tank"), "garbage").unwrap();
        let said = lines(&list, history.path(), &history.path().join("profile"), NOW);
        assert_eq!(said.len(), 3);
        assert!(
            said[0].starts_with("calendar vg0/data state=new"),
            "{said:?}"
        );
        assert!(
            said[1].starts_with("calendar zfs:tank/home state=current"),
            "{said:?}"
        );
        assert_eq!(said[2], "calendar zfs:tank state=unreadable");
    }
}
