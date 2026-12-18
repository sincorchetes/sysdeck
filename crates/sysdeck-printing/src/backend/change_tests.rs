use std::sync::Mutex;

use sysdeck_ipp::wire::Value;

use super::*;
use crate::fake_cupsd::{Answer, job_group, ok, printer_group, serve};
use crate::{
    connection::{DeviceUri, Kind},
    helper::Driver,
};

const GET_JOBS: u16 = 0x000A;
const GET_PRINTER: u16 = 0x000B;

struct Recording {
    calls: Mutex<Vec<String>>,
    answer: Result<(), AdminError>,
}

impl Recording {
    fn new(answer: Result<(), AdminError>) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            answer,
        })
    }

    fn note(&self, text: String) -> Result<(), AdminError> {
        self.calls.lock().unwrap().push(text);
        self.answer
    }
}

impl Admin for Recording {
    fn add(&self, printer: &NewPrinter) -> Result<(), AdminError> {
        self.note(format!("add {} {}", printer.name, printer.uri))
    }

    fn remove(&self, name: &PrinterName) -> Result<(), AdminError> {
        self.note(format!("remove {name}"))
    }

    fn set_default(&self, name: &PrinterName) -> Result<(), AdminError> {
        self.note(format!("default {name}"))
    }

    fn set_enabled(&self, name: &PrinterName, enabled: bool) -> Result<(), AdminError> {
        self.note(format!("enabled {name} {enabled}"))
    }

    fn set_accepting(&self, name: &PrinterName, accepting: bool) -> Result<(), AdminError> {
        self.note(format!("accepting {name} {accepting}"))
    }
}

fn hp() -> PrinterName {
    PrinterName::new("hp").unwrap()
}

fn backend(admin: &Arc<Recording>) -> Ipp {
    Ipp::new(Client::at("/nonexistent")).with_admin(admin.clone())
}

#[test]
fn every_change_is_one_call_to_the_helper() {
    let admin = Recording::new(Ok(()));
    let ipp = backend(&admin);
    for change in [
        Change::Default,
        Change::Enable(true),
        Change::Enable(false),
        Change::Accept(true),
        Change::Accept(false),
        Change::Remove,
    ] {
        ipp.change(change, &hp()).unwrap();
    }
    assert_eq!(
        *admin.calls.lock().unwrap(),
        [
            "default hp",
            "enabled hp true",
            "enabled hp false",
            "accepting hp true",
            "accepting hp false",
            "remove hp",
        ]
    );
}

#[test]
fn a_new_printer_is_one_call_to_the_helper() {
    let admin = Recording::new(Ok(()));
    let new = NewPrinter {
        name: hp(),
        uri: DeviceUri::build(Kind::Socket, "10.0.0.7", "", "").unwrap(),
        driver: Driver::Driverless,
    };
    backend(&admin).add(&new).unwrap();
    assert_eq!(
        *admin.calls.lock().unwrap(),
        ["add hp socket://10.0.0.7:9100"]
    );
    let denied = Recording::new(Err(AdminError::Denied));
    assert_eq!(backend(&denied).add(&new), Err(Failure::NeedsAuthorization));
}

#[test]
fn the_errors_of_the_helper_become_the_words_of_the_panel() {
    for (error, failure) in [
        (AdminError::HelperMissing, Failure::HelperMissing),
        (AdminError::Denied, Failure::NeedsAuthorization),
        (AdminError::Failed, Failure::Other),
    ] {
        let ipp = backend(&Recording::new(Err(error)));
        assert_eq!(ipp.change(Change::Remove, &hp()), Err(failure));
    }
    assert!(!Failure::HelperMissing.is_unreachable());
}

#[test]
fn one_printer_is_read_by_its_name() {
    let fake = serve(vec![ok(vec![printer_group("hp")])]);
    let printer = Ipp::new(fake.client()).printer(&hp()).unwrap();
    assert_eq!(printer.name, hp());
    assert_eq!(fake.operations(), [GET_PRINTER]);
}

#[test]
fn the_queue_counts_the_jobs_of_everyone() {
    let fake = serve(vec![ok(vec![
        job_group(1, 3, "u1"),
        job_group(2, 4, "u2"),
        job_group(3, 5, "u3"),
    ])]);
    assert_eq!(Ipp::new(fake.client()).queued(&hp()), Ok(3));
    assert_eq!(
        fake.first_request_value("my-jobs"),
        Some(Value::Boolean(false)),
        "the jobs of everyone, not only of the user"
    );
    let uri = fake.first_request_value("printer-uri");
    assert_eq!(
        uri.as_ref().and_then(Value::as_str),
        Some("ipp://localhost/printers/hp"),
        "that queue only"
    );
    assert_eq!(fake.operations(), [GET_JOBS]);
}

#[test]
fn the_installed_ppds_are_asked_with_the_query_and_come_back() {
    use sysdeck_ipp::wire::{Attribute, Group, GroupKind, StringKind};
    let group = Group::new(
        GroupKind::Printer,
        vec![Attribute::string("ppd-name", StringKind::Name, "lsb/a.ppd")],
    );
    let fake = serve(vec![ok(vec![group])]);
    let query = PpdQuery {
        make: Some("Acme".into()),
        device_id: None,
    };
    let ppds = Ipp::new(fake.client()).ppds(&query).unwrap();
    assert_eq!(ppds.len(), 1);
    assert_eq!(ppds[0].name.as_str(), "lsb/a.ppd");
    let make = fake.first_request_value("ppd-make");
    assert_eq!(make.as_ref().and_then(Value::as_str), Some("Acme"));
    assert_eq!(fake.operations(), [0x400C]);
}

#[test]
fn a_queue_that_cupsd_does_not_know_is_gone() {
    let fake = serve(vec![Answer(0x0406, vec![])]);
    assert_eq!(Ipp::new(fake.client()).queued(&hp()), Err(Failure::Gone));
}
