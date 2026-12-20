use super::*;
use crate::{
    model::{Delivered, JobState, Status},
    state::tests::inside,
};

fn running(files: u64) -> Status {
    Status {
        state: JobState::Running,
        files,
        bytes: files * 10,
    }
}

fn ended(state: JobState) -> Status {
    Status {
        state,
        files: 0,
        bytes: 0,
    }
}

/// Inside the snapshot, asking for the file on the second row, and `y` said: waiting for the job.
fn begun() -> (Browser, Pin) {
    let mut browser = inside();
    browser.step(1);
    browser.ask_restore();
    let pin = browser.confirm.clone().unwrap();
    assert_eq!(browser.answer(true), Some(Command::Restore(pin.clone())));
    (browser, pin)
}

/// The same, with the job known.
fn going() -> (Browser, Pin) {
    let (mut browser, pin) = begun();
    browser.started(&pin, Ok("job1".into()));
    (browser, pin)
}

#[test]
fn what_was_pinned_is_what_is_sent_whatever_is_read_meanwhile() {
    let mut browser = inside();
    browser.step(1);
    browser.ask_restore();
    let pinned = browser.confirm.clone().unwrap();
    browser.reload();
    browser.took_tree(
        "s2",
        "/",
        Ok(super::super::tests::list(vec![super::super::tests::entry(
            crate::model::Kind::File,
            "a b",
            "CHANGED",
        )])),
    );
    assert_eq!(
        browser.confirm.as_ref(),
        Some(&pinned),
        "nothing touched it"
    );
    assert_eq!(browser.answer(true), Some(Command::Restore(pinned.clone())));
    assert_eq!(browser.running.unwrap().pin, pinned);
}

#[test]
fn no_is_no_and_there_is_one_restore_at_a_time() {
    let mut browser = inside();
    browser.step(1);
    browser.ask_restore();
    assert_eq!(browser.answer(false), None);
    assert!(browser.confirm.is_none() && browser.running.is_none());
    assert_eq!(browser.answer(true), None, "there was nothing to answer");
    let (mut browser, _) = begun();
    browser.ask_restore();
    assert_eq!(browser.outcome, Some(Outcome::Hint(Hint::RestoreGoing)));
    assert!(browser.confirm.is_none());
}

#[test]
fn beginning_gives_the_job_or_says_why_not_and_an_answer_for_another_is_not_ours() {
    let (mut browser, pin) = begun();
    let other = Pin {
        id: "else".into(),
        ..pin.clone()
    };
    browser.started(&other, Ok("jobX".into()));
    assert_eq!(browser.running.as_ref().unwrap().job, None);
    browser.started(&pin, Ok("job1".into()));
    assert_eq!(
        browser.running.as_ref().unwrap().job.as_deref(),
        Some("job1")
    );
    let (mut browser, pin) = begun();
    browser.started(&pin, Err(Failure::Busy));
    assert!(browser.running.is_none());
    assert_eq!(browser.outcome, Some(Outcome::Failed(Failure::Busy)));
}

#[test]
fn what_is_written_so_far_is_kept_and_the_end_says_what_came_of_it() {
    let (mut browser, _) = going();
    browser.polled("job1", Ok(running(3)));
    let r = browser.running.clone().unwrap();
    assert_eq!((r.files, r.bytes, r.cancelling), (3, 30, false));
    browser.polled("other", Ok(running(9)));
    assert_eq!(browser.running.as_ref().unwrap().files, 3, "not this job");
    let delivered = Delivered {
        files: 5,
        folder: "/x".into(),
        ..Delivered::default()
    };
    browser.polled("job1", Ok(ended(JobState::Done(delivered.clone()))));
    assert_eq!(
        browser.outcome,
        Some(Outcome::Done {
            name: "a b".into(),
            delivered
        })
    );
    assert!(browser.running.is_none());
    browser.polled("job1", Ok(running(1)));
    assert!(browser.running.is_none(), "a late answer starts nothing");
}

#[test]
fn each_way_it_can_end_has_its_own_outcome() {
    for (state, expected) in [
        (JobState::Cancelled, Outcome::Stopped { name: "a b".into() }),
        (
            JobState::Failed(Failure::NoSpace),
            Outcome::Failed(Failure::NoSpace),
        ),
        (
            JobState::Failed(Failure::Failed),
            Outcome::Failed(Failure::Failed),
        ),
    ] {
        let (mut browser, _) = going();
        browser.polled("job1", Ok(ended(state)));
        assert_eq!(browser.outcome, Some(expected));
        assert!(browser.running.is_none());
    }
    let (mut browser, _) = going();
    browser.polled("job1", Err(Failure::Missing));
    assert_eq!(browser.outcome, Some(Outcome::Lost { name: "a b".into() }));
}

#[test]
fn a_failure_after_a_stop_is_not_confirmed_but_any_other_is_what_it_says() {
    let (mut browser, _) = going();
    assert!(browser.ask_stop().is_some());
    browser.polled("job1", Ok(ended(JobState::Failed(Failure::Failed))));
    assert_eq!(
        browser.outcome,
        Some(Outcome::StopNotConfirmed { name: "a b".into() })
    );
    let (mut browser, _) = going();
    browser.ask_stop();
    browser.polled("job1", Ok(ended(JobState::Failed(Failure::NoSpace))));
    assert_eq!(browser.outcome, Some(Outcome::Failed(Failure::NoSpace)));
}

#[test]
fn a_stop_is_one_for_each_restore_and_waits_for_the_job() {
    let (mut browser, _) = begun();
    assert_eq!(browser.ask_stop(), None, "the job is not known yet");
    assert_eq!(browser.outcome, Some(Outcome::Hint(Hint::Starting)));
    let (mut browser, _) = going();
    assert_eq!(browser.ask_stop(), Some(Command::Stop("job1".into())));
    assert!(browser.running.as_ref().unwrap().cancelling);
    assert_eq!(browser.ask_stop(), None, "once is enough");
    assert_eq!(Browser::default().ask_stop(), None, "nothing goes");
}

#[test]
fn the_service_saying_cancelling_is_remembered_and_a_stop_that_cannot_be_told_is_said() {
    let (mut browser, _) = going();
    browser.polled("job1", Ok(ended(JobState::Cancelling)));
    assert!(browser.running.as_ref().unwrap().cancelling);
    let (mut browser, _) = going();
    browser.ask_stop();
    browser.stopped("job1", Err(Failure::Denied));
    assert!(
        !browser.running.as_ref().unwrap().cancelling,
        "it can be asked again"
    );
    assert_eq!(browser.outcome, Some(Outcome::Failed(Failure::Denied)));
    browser.stopped("other", Err(Failure::Busy));
    assert_eq!(browser.outcome, Some(Outcome::Failed(Failure::Denied)));
    browser.stopped("job1", Ok(()));
    assert!(browser.running.is_some());
    browser.stopped("job1", Err(Failure::Missing));
    assert_eq!(browser.outcome, Some(Outcome::Lost { name: "a b".into() }));
    assert!(browser.running.is_none());
}

#[test]
fn a_service_that_cannot_be_asked_is_given_up_on_after_so_many_in_a_row() {
    let (mut browser, _) = going();
    for _ in 0..MOST_MISSES - 1 {
        browser.polled("job1", Err(Failure::Unavailable));
    }
    assert!(browser.running.is_some());
    browser.polled("job1", Ok(running(1)));
    for _ in 0..MOST_MISSES - 1 {
        browser.polled("job1", Err(Failure::Unavailable));
    }
    assert!(
        browser.running.is_some(),
        "a good answer forgave the others"
    );
    browser.polled("job1", Err(Failure::Unavailable));
    assert!(browser.running.is_none());
    assert_eq!(browser.outcome, Some(Outcome::Failed(Failure::Unavailable)));
}

#[test]
fn it_ends_when_the_job_ended_or_the_service_does_not_know_it() {
    assert!(ends(&Ok(ended(JobState::Cancelled))));
    assert!(ends(&Ok(ended(JobState::Failed(Failure::Failed)))));
    assert!(ends(&Ok(ended(JobState::Done(Delivered::default())))));
    assert!(ends(&Err(Failure::Missing)));
    assert!(!ends(&Ok(running(1))));
    assert!(!ends(&Ok(ended(JobState::Cancelling))));
    assert!(!ends(&Err(Failure::Unavailable)));
}
