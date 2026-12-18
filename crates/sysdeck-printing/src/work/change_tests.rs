use sysdeck_ipp::{PrinterState, SafeText};

use super::*;
use crate::fixtures::{Fake, printer};

fn hp() -> PrinterName {
    PrinterName::new("hp").unwrap()
}

fn with_identity(fake: &Fake, uuid: &str, time: i32) {
    let mut one = printer("hp");
    one.uuid = Some(SafeText::new(uuid, 255));
    one.state_change_time = Some(time);
    one.state = PrinterState::Idle;
    *fake.replaced.lock().unwrap() = Some(one);
}

fn pin_of(fake: &Fake, queued: usize) -> PrinterPin {
    PrinterPin::of(&fake.printer(&hp()).unwrap(), queued)
}

#[test]
fn the_pinned_printer_is_changed_after_a_fresh_read() {
    let fake = Fake::with_jobs(vec![]);
    with_identity(&fake, "urn:uuid:1", 5);
    let pin = pin_of(&fake, 0);
    let reply = run(&fake, Request::Change(Change::Enable(false), pin));
    assert_eq!(fake.changed(), [(Change::Enable(false), "hp".to_owned())]);
    assert!(matches!(
        reply,
        Reply::Changed(Change::Enable(false), Outcome::Done, Ok(_))
    ));
}

#[test]
fn a_printer_made_again_under_the_same_name_is_not_touched() {
    let fake = Fake::with_jobs(vec![]);
    with_identity(&fake, "urn:uuid:1", 5);
    let pin = pin_of(&fake, 0);
    with_identity(&fake, "urn:uuid:2", 5);
    let reply = run(&fake, Request::Change(Change::Remove, pin));
    assert!(fake.changed().is_empty());
    assert!(matches!(reply, Reply::Changed(_, Outcome::Changed, _)));
}

#[test]
fn a_state_that_moved_on_stops_a_pause_but_not_a_default() {
    let fake = Fake::with_jobs(vec![]);
    with_identity(&fake, "urn:uuid:1", 5);
    let pin = pin_of(&fake, 0);
    with_identity(&fake, "urn:uuid:1", 9);
    let paused = run(&fake, Request::Change(Change::Enable(false), pin.clone()));
    assert!(matches!(paused, Reply::Changed(_, Outcome::Changed, _)));
    assert!(fake.changed().is_empty());
    let default = run(&fake, Request::Change(Change::Default, pin));
    assert!(matches!(default, Reply::Changed(_, Outcome::Done, _)));
    assert_eq!(fake.changed(), [(Change::Default, "hp".to_owned())]);
}

#[test]
fn a_printer_that_is_gone_is_not_touched() {
    let fake = Fake::with_jobs(vec![]);
    let pin = pin_of(&fake, 0);
    let mut empty = Fake::with_jobs(vec![]);
    empty.printers = Ok(Printers {
        list: vec![],
        default: None,
    });
    let reply = run(&empty, Request::Change(Change::Remove, pin));
    assert!(empty.changed().is_empty());
    assert!(matches!(reply, Reply::Changed(_, Outcome::Changed, _)));
}

#[test]
fn a_refusal_of_the_helper_is_told_and_not_hidden() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.change_result = Err(Failure::NeedsAuthorization);
    let pin = pin_of(&fake, 0);
    let reply = run(&fake, Request::Change(Change::Default, pin));
    assert!(matches!(
        reply,
        Reply::Changed(_, Outcome::Refused(Failure::NeedsAuthorization), _)
    ));
    fake.change_result = Err(Failure::Gone);
    let pin = pin_of(&fake, 0);
    let reply = run(&fake, Request::Change(Change::Default, pin));
    assert!(matches!(reply, Reply::Changed(_, Outcome::Changed, _)));
}

#[test]
fn a_failure_of_the_fresh_read_stops_the_change() {
    let mut fake = Fake::with_jobs(vec![]);
    let pin = pin_of(&fake, 0);
    fake.printers = Err(Failure::NotRunning);
    let reply = run(&fake, Request::Change(Change::Default, pin));
    assert!(fake.changed().is_empty());
    assert!(matches!(
        reply,
        Reply::Changed(_, Outcome::Refused(Failure::NotRunning), _)
    ));
}

#[test]
fn the_removal_is_prepared_with_the_printer_and_the_jobs_that_wait() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.queued = 4;
    let Reply::Prepared(Ok(pin)) = run(&fake, Request::PrepareRemoval(hp())) else {
        panic!("not prepared");
    };
    assert_eq!((pin.name, pin.queued), (hp(), 4));
    let unknown = PrinterName::new("nope").unwrap();
    assert_eq!(
        run(&fake, Request::PrepareRemoval(unknown)),
        Reply::Prepared(Err(Failure::Gone))
    );
}
