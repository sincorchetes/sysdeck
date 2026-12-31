use std::sync::{Arc, Mutex};

use sysdeck_core::printing_service::{JobRow, NAME, PATH, PrinterDetail};
use sysdeck_testutil::PrivateBus;
use tokio::task::spawn_blocking;
use zbus::{DBusError, interface};

use super::*;

#[derive(Default)]
pub(super) struct Told {
    pub(super) reachable: bool,
    pub(super) rows: Vec<JobRow>,
    pub(super) details: Vec<PrinterDetail>,
    pub(super) refuse: Option<&'static str>,
    pub(super) acts: Mutex<Vec<(String, String, u32, String)>>,
}

#[derive(DBusError, Debug)]
#[zbus(prefix = "org.sysdeck.Printing1.Error")]
enum Refused {
    #[zbus(error)]
    ZBus(zbus::Error),
    Missing(String),
    Changed(String),
    Failed(String),
}

pub(super) struct Fake(pub(super) Arc<Told>);

impl Fake {
    fn answer(&self, what: &str, printer: &str, id: u32, uuid: &str) -> Result<(), Refused> {
        self.0
            .acts
            .lock()
            .unwrap()
            .push((what.into(), printer.into(), id, uuid.into()));
        match self.0.refuse {
            Some("missing") => Err(Refused::Missing("gone".into())),
            Some("changed") => Err(Refused::Changed("another".into())),
            Some(_) => Err(Refused::Failed("cups".into())),
            None => Ok(()),
        }
    }
}

#[interface(name = "org.sysdeck.Printing1")]
impl Fake {
    async fn status(&self) -> (bool, u32, u32, u32, u32, bool) {
        (self.0.reachable, 1, 1, 0, 0, false)
    }
    async fn list_printer_details(&self) -> Vec<PrinterDetail> {
        self.0.details.clone()
    }
    async fn list_jobs(&self) -> Vec<JobRow> {
        self.0.rows.clone()
    }
    async fn cancel(&self, printer: &str, id: u32, uuid: &str) -> Result<(), Refused> {
        self.answer("cancel", printer, id, uuid)
    }
    async fn hold(&self, printer: &str, id: u32, uuid: &str) -> Result<(), Refused> {
        self.answer("hold", printer, id, uuid)
    }
    async fn release(&self, printer: &str, id: u32, uuid: &str) -> Result<(), Refused> {
        self.answer("release", printer, id, uuid)
    }
}

pub(super) fn row(id: u32, state: &str, reason: &str) -> JobRow {
    (
        id,
        format!("urn:uuid:{id}"),
        "Office".into(),
        "report.pdf".into(),
        state.into(),
        reason.into(),
        12,
        1_700_000_000,
        0,
    )
}

/// A bus with the service on it, and the queue that asks it.
async fn with_service(told: Arc<Told>) -> (PrivateBus, Arc<AtTheDoor>, zbus::Connection) {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    server.object_server().at(PATH, Fake(told)).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let queue = Arc::new(AtTheDoor::over(bus.connect().await));
    (bus, queue, server)
}

pub(super) async fn jobs(queue: &Arc<AtTheDoor>) -> Result<Vec<Job>, Failure> {
    let queue = queue.clone();
    spawn_blocking(move || queue.jobs()).await.unwrap()
}

pub(super) async fn act(queue: &Arc<AtTheDoor>, action: Action, job: Job) -> Result<(), Failure> {
    let queue = queue.clone();
    spawn_blocking(move || queue.act(action, &job))
        .await
        .unwrap()
}

pub(super) fn read(id: u32) -> Job {
    job_of(&row(id, "pending", "")).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rows_of_the_service_are_the_jobs_of_the_panel() {
    let told = Arc::new(Told {
        reachable: true,
        rows: vec![
            row(7, "held", "job-hold-until-specified"),
            row(8, "bogus", ""),
        ],
        ..Told::default()
    });
    let (_bus, queue, _server) = with_service(told).await;
    let read = jobs(&queue).await.unwrap();
    assert_eq!(read.len(), 2);
    assert_eq!(read[0].id.get(), 7);
    assert_eq!(read[0].state, JobState::Held);
    assert_eq!(read[0].printer.as_ref().unwrap().to_string(), "Office");
    assert_eq!(read[0].name.as_str(), "report.pdf");
    assert_eq!(read[0].uuid.as_ref().unwrap().as_str(), "urn:uuid:7");
    assert_eq!(
        read[0].state_reasons[0].as_str(),
        "job-hold-until-specified"
    );
    assert_eq!(
        (read[0].size_kib, read[0].created, read[0].completed),
        (Some(12), Some(1_700_000_000), None)
    );
    assert_eq!(read[1].state, JobState::Unknown(0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_says_cups_does_not_answer_is_cups_not_running() {
    let (_bus, queue, _server) = with_service(Arc::new(Told::default())).await;
    assert_eq!(jobs(&queue).await.unwrap_err(), Failure::NotRunning);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_service_on_the_bus_is_told_as_that() {
    let bus = PrivateBus::start();
    let queue = Arc::new(AtTheDoor::over(bus.connect().await));
    assert_eq!(jobs(&queue).await.unwrap_err(), Failure::ServiceMissing);
    assert_eq!(
        act(&queue, Action::Cancel, read(1)).await.unwrap_err(),
        Failure::ServiceMissing
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_action_names_the_printer_the_id_and_the_uuid_that_were_read() {
    let told = Arc::new(Told {
        reachable: true,
        ..Told::default()
    });
    let (_bus, queue, _server) = with_service(told.clone()).await;
    for (action, word) in [
        (Action::Cancel, "cancel"),
        (Action::Hold, "hold"),
        (Action::Release, "release"),
    ] {
        act(&queue, action, read(5)).await.unwrap();
        let sent = told.acts.lock().unwrap().pop().unwrap();
        assert_eq!(sent, (word.into(), "Office".into(), 5, "urn:uuid:5".into()));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_service_refuses_is_told_in_the_words_of_the_panel() {
    for (refuse, expected) in [
        ("missing", Failure::Gone),
        ("changed", Failure::Gone),
        ("failed", Failure::Other),
    ] {
        let told = Arc::new(Told {
            reachable: true,
            refuse: Some(refuse),
            ..Told::default()
        });
        let (_bus, queue, _server) = with_service(told).await;
        assert_eq!(
            act(&queue, Action::Cancel, read(1)).await.unwrap_err(),
            expected,
            "{refuse}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_cannot_be_named_in_full_is_not_acted_on() {
    let told = Arc::new(Told {
        reachable: true,
        ..Told::default()
    });
    let (_bus, queue, _server) = with_service(told.clone()).await;
    let mut no_uuid = read(1);
    no_uuid.uuid = None;
    assert_eq!(
        act(&queue, Action::Cancel, no_uuid).await.unwrap_err(),
        Failure::Gone
    );
    let mut no_printer = read(1);
    no_printer.printer = None;
    assert_eq!(
        act(&queue, Action::Cancel, no_printer).await.unwrap_err(),
        Failure::Gone
    );
    assert!(told.acts.lock().unwrap().is_empty());
}

#[test]
fn a_row_that_is_not_a_job_is_left_out() {
    let mut bad = row(1, "pending", "");
    bad.0 = 0;
    assert!(job_of(&bad).is_none());
    let mut bad = row(1, "pending", "");
    bad.2 = "not a / queue".into();
    assert!(job_of(&bad).is_none());
}

#[test]
fn each_state_of_the_service_is_a_state_of_the_panel() {
    for (word, state) in [
        ("pending", JobState::Pending),
        ("held", JobState::Held),
        ("processing", JobState::Processing),
        ("stopped", JobState::Stopped),
        ("canceled", JobState::Canceled),
        ("aborted", JobState::Aborted),
        ("completed", JobState::Completed),
    ] {
        assert_eq!(state_of(word), state, "{word}");
    }
}

#[test]
fn a_time_of_zero_is_not_a_time() {
    assert_eq!(seconds(0), None);
    assert_eq!(seconds(5), Some(5));
    assert_eq!(seconds(u64::MAX), None);
}

#[test]
fn a_bus_that_cannot_be_reached_is_a_missing_service() {
    assert_eq!(
        failure(zbus::Error::Address("no such bus".into())),
        Failure::ServiceMissing
    );
    assert_eq!(
        failure(zbus::Error::InputOutput(Arc::new(std::io::Error::other(
            "gone"
        )))),
        Failure::ServiceMissing
    );
    assert_eq!(failure(zbus::Error::InvalidReply), Failure::Other);
}

fn detail(name: &str, default: bool) -> PrinterDetail {
    (
        name.into(),
        "stopped".into(),
        false,
        default,
        true,
        "ipps://office.lan/ipp/print".into(),
        "By the door".into(),
        "Floor 2".into(),
        "Acme LaserJet".into(),
        "urn:uuid:p".into(),
        77,
    )
}

async fn printers(queue: &Arc<AtTheDoor>) -> Result<Printers, Failure> {
    let queue = queue.clone();
    spawn_blocking(move || queue.printers()).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_details_of_the_service_are_the_printers_of_the_panel_with_the_default() {
    let told = Arc::new(Told {
        reachable: true,
        details: vec![detail("Office", true), detail("Lab", false)],
        ..Told::default()
    });
    let (_bus, queue, _server) = with_service(told).await;
    let read = printers(&queue).await.unwrap();
    assert_eq!(read.default, PrinterName::new("Office").ok());
    let office = &read.list[0];
    assert_eq!(office.name.as_str(), "Office");
    assert_eq!(office.state, PrinterState::Stopped);
    assert!(!office.accepting_jobs && office.shared);
    assert_eq!(
        office.device_uri.as_ref().unwrap().as_str(),
        "ipps://office.lan/ipp/print"
    );
    assert_eq!(office.location.as_str(), "Floor 2");
    assert_eq!(office.make_and_model.as_str(), "Acme LaserJet");
    assert_eq!(office.info.as_str(), "By the door");
    assert_eq!(office.uuid.as_ref().unwrap().as_str(), "urn:uuid:p");
    assert_eq!(office.state_change_time, Some(77));
    assert_eq!(read.list.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_default_printer_is_none_and_cups_down_or_no_service_are_told() {
    let told = Arc::new(Told {
        reachable: true,
        details: vec![detail("Office", false)],
        ..Told::default()
    });
    let (_bus, queue, _server) = with_service(told).await;
    assert_eq!(printers(&queue).await.unwrap().default, None);

    let (_bus, queue, _server) = with_service(Arc::new(Told::default())).await;
    assert_eq!(printers(&queue).await.unwrap_err(), Failure::NotRunning);

    let bus = PrivateBus::start();
    let queue = Arc::new(AtTheDoor::over(bus.connect().await));
    assert_eq!(printers(&queue).await.unwrap_err(), Failure::ServiceMissing);
}

#[test]
fn a_detail_that_is_not_a_printer_is_left_out_and_what_it_lacks_is_none() {
    let mut bad = detail("not a / queue", false);
    assert!(printer_of(&bad).is_none());
    bad = detail("Office", false);
    bad.5 = "not an address".into();
    bad.9 = String::new();
    bad.10 = 0;
    bad.1 = "something".into();
    let printer = printer_of(&bad).unwrap();
    assert!(printer.device_uri.is_none());
    assert!(printer.uuid.is_none());
    assert_eq!(printer.state_change_time, None);
    assert_eq!(printer.state, PrinterState::Unknown(0));
}

#[test]
fn each_state_of_a_printer_is_a_state_of_the_panel() {
    for (word, state) in [
        ("idle", PrinterState::Idle),
        ("processing", PrinterState::Processing),
        ("stopped", PrinterState::Stopped),
    ] {
        let mut one = detail("Office", false);
        one.1 = word.into();
        assert_eq!(printer_of(&one).unwrap().state, state, "{word}");
    }
}
