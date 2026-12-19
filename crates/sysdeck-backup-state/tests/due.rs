#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_state::{Due, Late, Outcome, Profile, VolumeState, due, late};

const H: u64 = 3600;
const NOW: u64 = 1_800_000_000;

fn profile() -> Profile {
    Profile::parse("interval_hours=24\nretry_hours=6\nmax_age_hours=48\n").unwrap()
}

fn ok_at(ago: u64) -> VolumeState {
    VolumeState::default().after(NOW - ago, Outcome::Done)
}

#[test]
fn a_volume_that_nothing_has_copied_is_due_at_once() {
    assert_eq!(due(NOW, &VolumeState::default(), &profile()), Due::Yes);
}

#[test]
fn a_copy_is_due_exactly_when_the_last_good_one_is_as_old_as_the_interval() {
    let p = profile();
    assert_eq!(due(NOW, &ok_at(0), &p), Due::NotYet { in_seconds: 24 * H });
    assert_eq!(
        due(NOW, &ok_at(10 * H), &p),
        Due::NotYet { in_seconds: 14 * H }
    );
    assert_eq!(
        due(NOW, &ok_at(24 * H - 1), &p),
        Due::NotYet { in_seconds: 1 }
    );
    assert_eq!(due(NOW, &ok_at(24 * H), &p), Due::Yes);
    assert_eq!(due(NOW, &ok_at(24 * H + 1), &p), Due::Yes);
    assert_eq!(due(NOW, &ok_at(1000 * H), &p), Due::Yes);
}

#[test]
fn a_failure_holds_the_next_try_for_the_retry_time_however_old_the_good_copy_is() {
    let p = profile();
    let failed = |ago: u64| ok_at(100 * H).after(NOW - ago, Outcome::Failed);
    assert_eq!(due(NOW, &failed(0), &p), Due::NotYet { in_seconds: 6 * H });
    assert_eq!(due(NOW, &failed(H), &p), Due::NotYet { in_seconds: 5 * H });
    assert_eq!(
        due(NOW, &failed(6 * H - 1), &p),
        Due::NotYet { in_seconds: 1 }
    );
    assert_eq!(
        due(NOW, &failed(6 * H), &p),
        Due::Yes,
        "after the retry time it is tried again"
    );
    assert_eq!(due(NOW, &failed(7 * H), &p), Due::Yes);
    let never_copied = VolumeState::default().after(NOW - H, Outcome::Failed);
    assert_eq!(
        due(NOW, &never_copied, &p),
        Due::NotYet { in_seconds: 5 * H },
        "no good copy at all"
    );
}

#[test]
fn a_failure_before_the_last_good_copy_holds_nothing_back() {
    let p = profile();
    let state = VolumeState::default()
        .after(NOW - 30 * H, Outcome::Failed)
        .after(NOW - 25 * H, Outcome::Done);
    assert_eq!(
        due(NOW, &state, &p),
        Due::Yes,
        "the good copy is the newer, and it is old"
    );
    let recent = VolumeState::default()
        .after(NOW - 2 * H, Outcome::Failed)
        .after(NOW - H, Outcome::Done);
    assert_eq!(due(NOW, &recent, &p), Due::NotYet { in_seconds: 23 * H });
}

#[test]
fn a_skip_holds_nothing_back() {
    let p = profile();
    for skip in [Outcome::Offline, Outcome::Busy] {
        let never = VolumeState::default().after(NOW, skip);
        assert_eq!(
            due(NOW, &never, &p),
            Due::Yes,
            "{skip:?}: tried again at the next hour"
        );
        let old = ok_at(30 * H).after(NOW - 60, skip);
        assert_eq!(due(NOW, &old, &p), Due::Yes, "{skip:?}");
        let fresh = ok_at(H).after(NOW - 60, skip);
        assert_eq!(
            due(NOW, &fresh, &p),
            Due::NotYet { in_seconds: 23 * H },
            "{skip:?}: the good copy decides"
        );
    }
}

#[test]
fn a_time_in_the_future_is_not_waited_for() {
    let p = profile();
    let ahead = VolumeState::default().after(NOW + 100 * H, Outcome::Done);
    assert_eq!(due(NOW, &ahead, &p), Due::Yes);
    let failed_ahead = VolumeState::default().after(NOW + 100 * H, Outcome::Failed);
    assert_eq!(due(NOW, &failed_ahead, &p), Due::Yes);
    assert_eq!(late(NOW, &ahead, &p), Late::No, "and it is not late either");
}

#[test]
fn a_volume_is_late_only_when_the_age_passes_the_limit() {
    let p = profile();
    assert_eq!(
        late(NOW, &VolumeState::default(), &p),
        Late::No,
        "never seen"
    );
    assert_eq!(late(NOW, &ok_at(0), &p), Late::No);
    assert_eq!(
        late(NOW, &ok_at(48 * H), &p),
        Late::No,
        "exactly the limit is not past it"
    );
    assert_eq!(
        late(NOW, &ok_at(48 * H + 1), &p),
        Late::Yes { for_seconds: 1 }
    );
    assert_eq!(
        late(NOW, &ok_at(72 * H), &p),
        Late::Yes {
            for_seconds: 24 * H
        }
    );
}

#[test]
fn a_volume_that_was_never_copied_is_late_from_the_time_it_was_first_seen() {
    let p = profile();
    let seen = |ago: u64| VolumeState::default().after(NOW - ago, Outcome::Offline);
    assert_eq!(late(NOW, &seen(10 * H), &p), Late::No);
    assert_eq!(late(NOW, &seen(48 * H), &p), Late::No);
    assert_eq!(
        late(NOW, &seen(50 * H), &p),
        Late::Yes { for_seconds: 2 * H }
    );
    // The first sight stays: later attempts do not move it.
    let later = seen(60 * H).after(NOW - H, Outcome::Offline);
    assert_eq!(
        late(NOW, &later, &p),
        Late::Yes {
            for_seconds: 12 * H
        }
    );
    // A good copy is the reference once there is one.
    let copied = seen(60 * H).after(NOW - H, Outcome::Done);
    assert_eq!(late(NOW, &copied, &p), Late::No);
}

#[test]
fn a_failure_in_the_same_second_as_the_good_copy_is_not_after_it() {
    let p = profile();
    let state = VolumeState {
        ok: Some(NOW - H),
        failed: Some(NOW - H),
        last: Some((NOW - H, Outcome::Failed)),
        since: Some(NOW - 100 * H),
    };
    assert_eq!(
        due(NOW, &state, &p),
        Due::NotYet { in_seconds: 23 * H },
        "the good copy decides"
    );
}
