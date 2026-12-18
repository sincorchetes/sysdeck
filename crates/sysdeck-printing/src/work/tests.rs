use sysdeck_ipp::JobState::{Canceled, Completed, Held, Pending, Processing};

use super::*;
use crate::fixtures::{Fake, job};

fn pinned(fake: &Fake, n: i32) -> Pin {
    Pin::of(&fake.job(crate::fixtures::id(n)).unwrap())
}

#[test]
fn an_action_is_allowed_only_where_it_makes_sense() {
    for (action, state, allowed) in [
        (Action::Cancel, Pending, true),
        (Action::Cancel, Held, true),
        (Action::Cancel, Processing, true),
        (Action::Cancel, Completed, false),
        (Action::Cancel, Canceled, false),
        (Action::Hold, Pending, true),
        (Action::Hold, Held, false),
        (Action::Hold, Processing, false),
        (Action::Release, Held, true),
        (Action::Release, Pending, false),
        (Action::Release, Completed, false),
    ] {
        assert_eq!(action.allowed(state), allowed, "{action:?} on {state:?}");
    }
}

#[test]
fn the_pinned_job_is_acted_on_after_a_fresh_read() {
    let fake = Fake::with_jobs(vec![job(7, Pending)]);
    let pin = pinned(&fake, 7);
    let reply = run(&fake, Request::Act(Action::Cancel, pin));
    assert_eq!(fake.acted(), [(Action::Cancel, 7)]);
    assert!(matches!(reply, Reply::Acted(_, Outcome::Done, Ok(_))));
}

#[test]
fn a_job_whose_id_was_reused_is_not_touched() {
    let fake = Fake::with_jobs(vec![job(7, Pending)]);
    let pin = pinned(&fake, 7);
    let mut other = job(7, Pending);
    other.uuid = Some(sysdeck_ipp::SafeText::new("urn:uuid:other", 255));
    *fake.jobs.lock().unwrap() = Ok(vec![other]);
    let reply = run(&fake, Request::Act(Action::Cancel, pin));
    assert!(fake.acted().is_empty());
    assert!(matches!(reply, Reply::Acted(_, Outcome::Changed, _)));
}

#[test]
fn a_job_of_another_owner_under_the_same_id_is_not_touched() {
    let fake = Fake::with_jobs(vec![job(7, Pending)]);
    let pin = pinned(&fake, 7);
    let mut other = job(7, Pending);
    other.owner = sysdeck_ipp::SafeText::new("mallory", 255);
    *fake.jobs.lock().unwrap() = Ok(vec![other]);
    run(&fake, Request::Act(Action::Cancel, pin));
    assert!(fake.acted().is_empty());
}

#[test]
fn a_job_with_a_uuid_that_lost_it_is_not_the_pinned_one() {
    let fake = Fake::with_jobs(vec![job(7, Pending)]);
    let pin = pinned(&fake, 7);
    let mut other = job(7, Pending);
    other.uuid = None;
    assert!(!pin.is(&other));
    assert!(pin.is(&job(7, Pending)));
}

#[test]
fn a_job_that_finished_or_moved_on_is_not_touched() {
    for (now, action) in [
        (Completed, Action::Cancel),
        (Held, Action::Hold),
        (Pending, Action::Release),
    ] {
        let fake = Fake::with_jobs(vec![job(7, Pending)]);
        let pin = pinned(&fake, 7);
        *fake.jobs.lock().unwrap() = Ok(vec![job(7, now)]);
        let reply = run(&fake, Request::Act(action, pin));
        assert!(fake.acted().is_empty(), "{action:?} on {now:?}");
        assert!(matches!(reply, Reply::Acted(_, Outcome::Changed, _)));
    }
}

#[test]
fn a_job_that_is_gone_is_a_change_and_not_a_failure() {
    let fake = Fake::with_jobs(vec![job(7, Pending)]);
    let pin = pinned(&fake, 7);
    *fake.jobs.lock().unwrap() = Ok(vec![]);
    let reply = run(&fake, Request::Act(Action::Cancel, pin));
    assert!(matches!(reply, Reply::Acted(_, Outcome::Changed, Ok(_))));
}

#[test]
fn a_refusal_of_cupsd_is_reported_as_it_is() {
    let mut fake = Fake::with_jobs(vec![job(7, Pending)]);
    fake.act_result = Err(Failure::NeedsAuthorization);
    let pin = pinned(&fake, 7);
    let reply = run(&fake, Request::Act(Action::Cancel, pin));
    assert_eq!(fake.acted().len(), 1);
    assert!(matches!(
        reply,
        Reply::Acted(_, Outcome::Refused(Failure::NeedsAuthorization), _)
    ));
}

#[test]
fn a_job_that_vanishes_while_acting_is_a_change() {
    let mut fake = Fake::with_jobs(vec![job(7, Pending)]);
    fake.act_result = Err(Failure::Gone);
    let pin = pinned(&fake, 7);
    let reply = run(&fake, Request::Act(Action::Hold, pin));
    assert!(matches!(reply, Reply::Acted(_, Outcome::Changed, _)));
}

#[test]
fn a_failed_read_before_acting_stops_the_action() {
    let fake = Fake::with_jobs(vec![job(7, Pending)]);
    let pin = pinned(&fake, 7);
    *fake.jobs.lock().unwrap() = Err(Failure::NotRunning);
    let reply = run(&fake, Request::Act(Action::Cancel, pin));
    assert!(fake.acted().is_empty());
    assert_eq!(
        reply,
        Reply::Acted(
            Action::Cancel,
            Outcome::Refused(Failure::NotRunning),
            Err(Failure::NotRunning)
        )
    );
}

#[test]
fn reads_answer_with_what_the_backend_says() {
    let fake = Fake::with_jobs(vec![job(1, Pending)]);
    assert!(matches!(run(&fake, Request::Jobs), Reply::Jobs(Ok(jobs)) if jobs.len() == 1));
    assert!(matches!(run(&fake, Request::Printers), Reply::Printers(Ok(p)) if p.list.len() == 1));
}
