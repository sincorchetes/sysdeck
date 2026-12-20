#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_state::{Due, Outcome, Profile, Standing, VolumeState, due, standing};

fn after(outcome: Outcome) -> VolumeState {
    VolumeState::default().after(1_000, outcome)
}

#[test]
fn each_last_attempt_has_its_own_word_and_a_disk_that_is_away_is_not_a_pin_error() {
    let cases = [
        (VolumeState::default(), Standing::New, "new"),
        (after(Outcome::Done), Standing::Current, "current"),
        (after(Outcome::Offline), Standing::Offline, "offline"),
        (after(Outcome::Busy), Standing::Busy, "busy"),
        (after(Outcome::Failed), Standing::Failing, "failing"),
        (after(Outcome::Wrong), Standing::PinError, "pin-error"),
    ];
    for (state, expected, word) in cases {
        assert_eq!(standing(&state), expected);
        assert_eq!(expected.word(), word);
    }
}

#[test]
fn the_standing_is_that_of_the_last_attempt_so_a_good_copy_clears_a_pin_error() {
    let wrong = after(Outcome::Wrong);
    assert_eq!(
        standing(&wrong.after(2_000, Outcome::Offline)),
        Standing::Offline
    );
    assert_eq!(
        standing(&wrong.after(2_000, Outcome::Done)),
        Standing::Current
    );
}

#[test]
fn a_repository_that_is_another_one_is_remembered_as_a_failure_that_holds_the_retry_back() {
    let wrong = after(Outcome::Wrong);
    assert_eq!((wrong.ok, wrong.failed), (None, Some(1_000)));
    let held = due(1_000 + 3_600, &wrong, &Profile::default());
    assert_eq!(
        held,
        Due::NotYet {
            in_seconds: 5 * 3_600
        }
    );
    let line = wrong.encode();
    assert_eq!(
        line,
        "state since=1000 ok=- failed=1000 last=1000 outcome=wrong\n"
    );
    assert_eq!(VolumeState::decode(&line).unwrap(), wrong);
}
