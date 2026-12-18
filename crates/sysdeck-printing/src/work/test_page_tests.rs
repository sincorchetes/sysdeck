use super::*;
use crate::fixtures::{Fake, printer};

fn listed() -> Request {
    Request::TestPage {
        printer: printer("hp"),
        is_default: false,
        when: 0,
    }
}

#[test]
fn a_test_page_reads_the_printer_then_prints_a_pdf() {
    let fake = Fake::with_jobs(vec![]);
    let reply = run(&fake, listed());
    let Reply::Printed(name, Ok(job)) = reply else {
        panic!("{reply:?}");
    };
    assert_eq!((name.as_str(), job.get()), ("hp", 99));
    assert_eq!(fake.prints.lock().unwrap().len(), 1);
}

#[test]
fn a_printer_that_will_not_tell_more_still_gets_a_page_with_blanks() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.extra = Err(Failure::NeedsAuthorization);
    run(&fake, listed());
    let prints = fake.prints.lock().unwrap();
    assert!(String::from_utf8_lossy(&prints[0].1).contains("(Firmware: not reported)"));
}

#[test]
fn a_cupsd_that_is_not_running_gets_no_page() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.extra = Err(Failure::NotRunning);
    let reply = run(&fake, listed());
    assert!(matches!(reply, Reply::Printed(_, Err(Failure::NotRunning))));
    assert!(fake.prints.lock().unwrap().is_empty());
}

#[test]
fn a_refused_print_is_reported() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.print_result = Err(Failure::NeedsAuthorization);
    let reply = run(&fake, listed());
    assert!(matches!(
        reply,
        Reply::Printed(_, Err(Failure::NeedsAuthorization))
    ));
}
