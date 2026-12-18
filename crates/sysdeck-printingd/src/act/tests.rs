use sysdeck_ipp::{JobState, codes::Status};

use super::*;
use crate::testing::{Fake, USER, job};

fn fake_with(state: JobState) -> Fake {
    Fake::with(vec![], vec![job(5, "urn:uuid:a", "Office", state, &[])])
}

fn pin(uuid: &str) -> Pin<'_> {
    Pin {
        printer: "Office",
        id: 5,
        uuid,
    }
}

fn acted(fake: &Fake) -> Vec<(Action, i32)> {
    fake.acted.lock().unwrap().clone()
}

#[test]
fn each_action_is_done_in_the_states_it_fits() {
    let table = [
        (
            Action::Cancel,
            [
                JobState::Pending,
                JobState::Held,
                JobState::Processing,
                JobState::Stopped,
            ],
        ),
        (Action::Hold, [JobState::Pending; 4]),
        (Action::Release, [JobState::Held; 4]),
        (
            Action::Retry,
            [
                JobState::Completed,
                JobState::Aborted,
                JobState::Canceled,
                JobState::Completed,
            ],
        ),
    ];
    for (action, states) in table {
        for state in states {
            let fake = fake_with(state);
            assert_eq!(
                act(&fake, USER, action, &pin("urn:uuid:a")),
                Ok(()),
                "{action:?} {state:?}"
            );
            assert_eq!(acted(&fake), [(action, 5)]);
        }
    }
}

#[test]
fn an_action_is_not_done_in_a_state_it_does_not_fit() {
    let table = [
        (
            Action::Cancel,
            [JobState::Completed, JobState::Aborted, JobState::Canceled],
        ),
        (
            Action::Hold,
            [JobState::Held, JobState::Processing, JobState::Completed],
        ),
        (
            Action::Release,
            [JobState::Pending, JobState::Processing, JobState::Aborted],
        ),
        (
            Action::Retry,
            [JobState::Pending, JobState::Held, JobState::Processing],
        ),
    ];
    for (action, states) in table {
        for state in states {
            let fake = fake_with(state);
            let result = act(&fake, USER, action, &pin("urn:uuid:a"));
            assert!(
                matches!(result, Err(Refused::Changed(_))),
                "{action:?} {state:?}"
            );
            assert!(acted(&fake).is_empty());
        }
    }
}

#[test]
fn a_job_that_is_not_the_one_that_was_shown_is_left_alone() {
    let fake = fake_with(JobState::Pending);
    for wrong in ["urn:uuid:b", ""] {
        let result = act(&fake, USER, Action::Cancel, &pin(wrong));
        assert!(matches!(result, Err(Refused::Changed(_))), "{wrong}");
    }
    let elsewhere = Pin {
        printer: "Other",
        id: 5,
        uuid: "urn:uuid:a",
    };
    assert!(matches!(
        act(&fake, USER, Action::Cancel, &elsewhere),
        Err(Refused::Changed(_))
    ));
    assert!(matches!(
        act(&fake, "mallory", Action::Cancel, &pin("urn:uuid:a")),
        Err(Refused::Changed(_))
    ));
    assert!(acted(&fake).is_empty());
}

#[test]
fn a_job_with_no_uuid_cannot_be_pinned_so_it_is_never_acted_on() {
    let fake = fake_with(JobState::Pending);
    fake.jobs.lock().unwrap()[0].uuid = None;
    for uuid in ["", "urn:uuid:a"] {
        assert!(matches!(
            act(&fake, USER, Action::Cancel, &pin(uuid)),
            Err(Refused::Changed(_))
        ));
    }
    assert!(acted(&fake).is_empty());
}

#[test]
fn a_job_that_is_gone_or_never_was_is_missing() {
    let fake = fake_with(JobState::Pending);
    let gone = Pin {
        printer: "Office",
        id: 6,
        uuid: "urn:uuid:a",
    };
    assert!(matches!(
        act(&fake, USER, Action::Cancel, &gone),
        Err(Refused::Missing(_))
    ));
    let huge = Pin {
        printer: "Office",
        id: u32::MAX,
        uuid: "urn:uuid:a",
    };
    assert!(matches!(
        act(&fake, USER, Action::Cancel, &huge),
        Err(Refused::Missing(_))
    ));
    let zero = Pin {
        printer: "Office",
        id: 0,
        uuid: "urn:uuid:a",
    };
    assert!(matches!(
        act(&fake, USER, Action::Cancel, &zero),
        Err(Refused::Missing(_))
    ));
}

#[test]
fn cups_not_answering_is_a_failure_with_its_reason() {
    let fake = fake_with(JobState::Pending);
    fake.down.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        act(&fake, USER, Action::Cancel, &pin("urn:uuid:a")),
        Err(Refused::Failed("CUPS is not running".into()))
    );
}

#[test]
fn a_document_that_cupsd_no_longer_holds_cannot_be_printed_again() {
    let fake = fake_with(JobState::Completed);
    *fake.act_fails_with.lock().unwrap() = Some(Status::NOT_POSSIBLE);
    let result = act(&fake, USER, Action::Retry, &pin("urn:uuid:a"));
    assert!(matches!(result, Err(Refused::Failed(why)) if why.contains("document is gone")));
    *fake.act_fails_with.lock().unwrap() = Some(Status::NOT_FOUND);
    let other = act(&fake, USER, Action::Retry, &pin("urn:uuid:a"));
    assert!(matches!(other, Err(Refused::Failed(why)) if !why.contains("document is gone")));
}

#[test]
fn what_went_wrong_is_said_in_a_bounded_line() {
    use sysdeck_ipp::{Error, SafeText};
    assert_eq!(describe(&Error::Timeout), "CUPS did not answer in time");
    assert_eq!(
        describe(&Error::UntrustedPeer),
        "CUPS gave an answer that cannot be used"
    );
    let long = Error::Ipp {
        status: Status::NOT_POSSIBLE,
        message: SafeText::new(&"w".repeat(255), 255),
    };
    assert!(describe(&long).chars().count() <= sysdeck_core::printing_service::MOST_REASON);
}

#[test]
fn an_error_of_cups_other_than_not_found_is_a_failure_not_a_missing_job() {
    let fake = fake_with(JobState::Pending);
    *fake.job_fails_with.lock().unwrap() = Some(Status::NOT_POSSIBLE);
    let result = act(&fake, USER, Action::Cancel, &pin("urn:uuid:a"));
    assert!(matches!(result, Err(Refused::Failed(_))));
}

#[test]
fn what_cupsd_said_is_what_the_user_is_told() {
    use sysdeck_ipp::{Error, SafeText};
    let said = Error::Ipp {
        status: Status::NOT_FOUND,
        message: SafeText::new("Not authorized", 255),
    };
    assert_eq!(describe(&said), "Not authorized");
}
