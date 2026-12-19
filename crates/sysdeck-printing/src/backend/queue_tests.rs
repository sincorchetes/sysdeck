//! A backend with a service for the queue never asks cupsd for it.

use std::sync::Mutex;

use sysdeck_ipp::{Client, JobState, PrinterName};

use super::*;
use crate::fixtures::{id, job, printer};

struct Stub {
    read: Result<Vec<Job>, Failure>,
    printers: Result<Printers, Failure>,
    acts: Mutex<Vec<(Action, i32)>>,
}

impl Queue for Stub {
    fn jobs(&self) -> Result<Vec<Job>, Failure> {
        self.read.clone()
    }

    fn act(&self, action: Action, job: &Job) -> Result<(), Failure> {
        self.acts.lock().unwrap().push((action, job.id.get()));
        Ok(())
    }

    fn printers(&self) -> Result<Printers, Failure> {
        self.printers.clone()
    }
}

/// A backend whose cupsd is not there at all: whatever is answered did not come from it.
fn backend(read: Result<Vec<Job>, Failure>) -> (Ipp, Arc<Stub>) {
    let stub = Arc::new(Stub {
        read,
        printers: Ok(Printers {
            list: vec![printer("Office")],
            default: PrinterName::new("Office").ok(),
        }),
        acts: Mutex::new(Vec::new()),
    });
    let ipp = Ipp::new(Client::at("/nonexistent/sysdeck/cups.sock")).with_queue(stub.clone());
    (ipp, stub)
}

#[test]
fn the_queue_is_what_the_service_says_and_it_follows_the_service() {
    let (ipp, _) = backend(Ok(vec![job(3, JobState::Pending)]));
    assert!(ipp.follows_service());
    assert_eq!(ipp.jobs().unwrap().len(), 1);
    assert!(!Ipp::new(Client::at("/nonexistent/sysdeck/cups.sock")).follows_service());
}

#[test]
fn one_job_is_found_in_the_queue_of_the_service_or_is_gone() {
    let (ipp, _) = backend(Ok(vec![job(3, JobState::Pending), job(4, JobState::Held)]));
    assert_eq!(ipp.job(id(4)).unwrap().state, JobState::Held);
    assert_eq!(ipp.job(id(9)).unwrap_err(), Failure::Gone);
}

#[test]
fn a_service_that_is_missing_is_not_replaced_by_cupsd() {
    let (ipp, _) = backend(Err(Failure::ServiceMissing));
    assert_eq!(ipp.jobs().unwrap_err(), Failure::ServiceMissing);
    assert_eq!(ipp.job(id(1)).unwrap_err(), Failure::ServiceMissing);
}

#[test]
fn cups_that_the_service_cannot_reach_is_told_as_cups_not_running() {
    let (ipp, _) = backend(Err(Failure::NotRunning));
    assert_eq!(ipp.jobs().unwrap_err(), Failure::NotRunning);
}

#[test]
fn an_action_goes_to_the_service_with_the_job_that_was_read() {
    let (ipp, stub) = backend(Ok(vec![]));
    ipp.act(Action::Hold, &job(6, JobState::Pending)).unwrap();
    assert_eq!(*stub.acts.lock().unwrap(), vec![(Action::Hold, 6)]);
}

#[test]
fn the_printers_are_what_the_service_says_and_not_what_cupsd_says() {
    // The cupsd of this backend is not there: an answer is the service's.
    let (ipp, _) = backend(Ok(vec![]));
    let printers = ipp.printers().unwrap();
    assert_eq!(printers.list.len(), 1);
    assert_eq!(printers.default, PrinterName::new("Office").ok());
}

#[test]
fn the_printers_without_their_service_are_told_so_and_cupsd_is_not_asked() {
    let (mut ipp, _) = backend(Ok(vec![]));
    ipp.queue = Some(Arc::new(Stub {
        read: Ok(vec![]),
        printers: Err(Failure::ServiceMissing),
        acts: Mutex::new(Vec::new()),
    }));
    assert_eq!(ipp.printers().unwrap_err(), Failure::ServiceMissing);
}

#[test]
fn cups_that_the_service_cannot_reach_is_cups_not_running_for_the_printers_too() {
    let (mut ipp, _) = backend(Ok(vec![]));
    ipp.queue = Some(Arc::new(Stub {
        read: Ok(vec![]),
        printers: Err(Failure::NotRunning),
        acts: Mutex::new(Vec::new()),
    }));
    assert_eq!(ipp.printers().unwrap_err(), Failure::NotRunning);
}
