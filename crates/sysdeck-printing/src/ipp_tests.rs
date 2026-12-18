//! The real backend against a fake cupsd on a unix socket: what goes over the wire, in which
//! order, and what the panel's work does with the answers.

use sysdeck_ipp::{Client, JobState};

use crate::{
    backend::{Action, Failure, Ipp, PrintBackend as _},
    fake_cupsd::{Answer, job_group, ok, printer_group, serve},
    fixtures::job,
    work::{Outcome, Pin, Reply, Request, run},
};

const GET_JOB: u16 = 0x0009;
const PRINT_JOB: u16 = 0x0002;
const GET_JOBS: u16 = 0x000A;
const GET_PRINTER: u16 = 0x000B;
const CANCEL: u16 = 0x0008;
const HOLD: u16 = 0x000C;
const GET_DEFAULT: u16 = 0x4001;
const GET_PRINTERS: u16 = 0x4002;
const NOT_FOUND: u16 = 0x0406;
const NOT_AUTHORIZED: u16 = 0x0403;

fn pending_job() -> sysdeck_ipp::Job {
    job(5, JobState::Pending)
}

#[test]
fn the_printers_come_with_the_default_of_the_system() {
    let fake = serve(vec![
        ok(vec![printer_group("hp"), printer_group("brother")]),
        ok(vec![printer_group("brother")]),
    ]);
    let printers = Ipp::new(fake.client()).printers().unwrap();
    assert_eq!(printers.list.len(), 2);
    assert_eq!(printers.default.unwrap().as_str(), "brother");
    assert_eq!(fake.operations(), [GET_PRINTERS, GET_DEFAULT]);
}

#[test]
fn a_system_without_a_default_still_lists_its_printers() {
    let fake = serve(vec![
        ok(vec![printer_group("hp")]),
        Answer(NOT_FOUND, vec![]),
    ]);
    let printers = Ipp::new(fake.client()).printers().unwrap();
    assert_eq!(printers.list.len(), 1);
    assert_eq!(printers.default, None);
}

#[test]
fn an_answer_without_a_printer_is_no_default_too() {
    let fake = serve(vec![ok(vec![printer_group("hp")]), ok(vec![])]);
    let printers = Ipp::new(fake.client()).printers().unwrap();
    assert_eq!((printers.list.len(), printers.default), (1, None));
}

#[test]
fn a_real_failure_when_asking_for_the_default_is_not_hidden() {
    let fake = serve(vec![
        ok(vec![printer_group("hp")]),
        Answer(NOT_AUTHORIZED, vec![]),
    ]);
    assert_eq!(
        Ipp::new(fake.client()).printers().unwrap_err(),
        Failure::NeedsAuthorization
    );
}

#[test]
fn the_queue_is_the_jobs_of_the_user_that_are_not_completed() {
    let fake = serve(vec![ok(vec![job_group(5, 3, "urn:uuid:5")])]);
    let jobs = Ipp::new(fake.client()).jobs().unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].id.get(), 5);
    assert_eq!(fake.operations(), [GET_JOBS]);
}

#[test]
fn a_cancel_reads_the_job_again_then_cancels_then_reads_the_queue() {
    let fake = serve(vec![
        ok(vec![job_group(5, 3, "urn:uuid:5")]),
        ok(vec![]),
        ok(vec![]),
    ]);
    let backend = Ipp::new(fake.client());
    let reply = run(
        &backend,
        Request::Act(Action::Cancel, Pin::of(&pending_job())),
    );
    assert_eq!(
        reply,
        Reply::Acted(Action::Cancel, Outcome::Done, Ok(vec![]))
    );
    assert_eq!(fake.operations(), [GET_JOB, CANCEL, GET_JOBS]);
}

#[test]
fn a_job_whose_number_now_belongs_to_another_is_never_canceled() {
    let fake = serve(vec![
        ok(vec![job_group(5, 3, "urn:uuid:other")]),
        ok(vec![]),
    ]);
    let backend = Ipp::new(fake.client());
    let reply = run(
        &backend,
        Request::Act(Action::Cancel, Pin::of(&pending_job())),
    );
    assert!(matches!(reply, Reply::Acted(_, Outcome::Changed, Ok(_))));
    assert_eq!(fake.operations(), [GET_JOB, GET_JOBS]);
}

#[test]
fn a_job_that_finished_meanwhile_is_not_held() {
    let fake = serve(vec![ok(vec![job_group(5, 9, "urn:uuid:5")]), ok(vec![])]);
    let backend = Ipp::new(fake.client());
    let reply = run(
        &backend,
        Request::Act(Action::Hold, Pin::of(&pending_job())),
    );
    assert!(matches!(reply, Reply::Acted(_, Outcome::Changed, _)));
    assert_eq!(fake.operations(), [GET_JOB, GET_JOBS]);
}

#[test]
fn a_job_that_cupsd_no_longer_knows_is_a_change() {
    let fake = serve(vec![Answer(NOT_FOUND, vec![]), ok(vec![])]);
    let backend = Ipp::new(fake.client());
    let reply = run(
        &backend,
        Request::Act(Action::Cancel, Pin::of(&pending_job())),
    );
    assert!(matches!(reply, Reply::Acted(_, Outcome::Changed, _)));
}

#[test]
fn a_policy_that_forbids_the_action_is_told_and_not_retried() {
    let fake = serve(vec![
        ok(vec![job_group(5, 3, "urn:uuid:5")]),
        Answer(NOT_AUTHORIZED, vec![]),
        ok(vec![]),
    ]);
    let backend = Ipp::new(fake.client());
    let reply = run(
        &backend,
        Request::Act(Action::Hold, Pin::of(&pending_job())),
    );
    assert!(matches!(
        reply,
        Reply::Acted(_, Outcome::Refused(Failure::NeedsAuthorization), _)
    ));
    assert_eq!(fake.operations(), [GET_JOB, HOLD, GET_JOBS]);
}

#[test]
fn without_a_socket_cups_is_not_running() {
    let backend = Ipp::new(Client::at("/nonexistent/sysdeck/cups.sock"));
    assert_eq!(backend.printers().unwrap_err(), Failure::NotRunning);
    assert_eq!(backend.jobs().unwrap_err(), Failure::NotRunning);
}

#[test]
fn a_test_page_is_one_print_job_after_one_read_of_the_printer() {
    let fake = serve(vec![
        ok(vec![printer_group("hp")]),
        ok(vec![job_group(77, 3, "urn:uuid:77")]),
    ]);
    let backend = Ipp::new(fake.client());
    let request = Request::TestPage {
        printer: crate::fixtures::printer("hp"),
        is_default: true,
        when: 0,
    };
    let Reply::Printed(name, Ok(job)) = run(&backend, request) else {
        panic!("not printed");
    };
    assert_eq!((name.as_str(), job.get()), ("hp", 77));
    assert_eq!(fake.operations(), [GET_PRINTER, PRINT_JOB]);
}
