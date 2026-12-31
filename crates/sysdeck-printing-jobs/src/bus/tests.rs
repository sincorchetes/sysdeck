//! The box against a service on a private bus that says what it is told to and remembers what it
//! was asked.

use std::{
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, channel},
    },
    time::Duration,
};

use sysdeck_core::printing_service::{JobRow, NAME, PATH};
use sysdeck_testutil::PrivateBus;
use tokio::sync::mpsc::unbounded_channel;
use zbus::{DBusError, interface};

use super::*;

#[derive(Default)]
pub(super) struct Told {
    pub(super) reachable: bool,
    pub(super) rows: Mutex<Vec<JobRow>>,
    pub(super) refuse: Option<&'static str>,
    /// What fails: the status, or the list of jobs.
    pub(super) fails: Option<&'static str>,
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
    async fn status(&self) -> Result<(bool, u32, u32, u32, u32, bool), Refused> {
        match self.0.fails {
            Some("status") => Err(Refused::Failed("cups".into())),
            _ => Ok((self.0.reachable, 1, 1, 0, 0, false)),
        }
    }
    async fn list_jobs(&self) -> Result<Vec<JobRow>, Refused> {
        match self.0.fails {
            Some("list") => Err(Refused::Failed("cups".into())),
            Some("gone") => Err(Refused::ZBus(zbus::Error::FDO(Box::new(
                zbus::fdo::Error::ServiceUnknown("gone".into()),
            )))),
            _ => Ok(self.0.rows.lock().unwrap().clone()),
        }
    }
    async fn cancel(&self, p: &str, id: u32, u: &str) -> Result<(), Refused> {
        self.answer("cancel", p, id, u)
    }
    async fn hold(&self, p: &str, id: u32, u: &str) -> Result<(), Refused> {
        self.answer("hold", p, id, u)
    }
    async fn release(&self, p: &str, id: u32, u: &str) -> Result<(), Refused> {
        self.answer("release", p, id, u)
    }
    async fn retry(&self, p: &str, id: u32, u: &str) -> Result<(), Refused> {
        self.answer("retry", p, id, u)
    }
}

pub(super) fn row(id: u32, state: &str) -> JobRow {
    (
        id,
        format!("urn:uuid:{id}"),
        "Office".into(),
        "a".into(),
        state.into(),
        String::new(),
        1,
        5,
        0,
    )
}

async fn with_service(told: Arc<Told>) -> (PrivateBus, Connection, Connection) {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    server.object_server().at(PATH, Fake(told)).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let client = bus.connect().await;
    (bus, server, client)
}

pub(super) fn pin(id: u32) -> Pin {
    Pin {
        printer: "Office".into(),
        id,
        uuid: format!("urn:uuid:{id}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_jobs_of_the_service_are_read_by_group() {
    let told = Arc::new(Told {
        reachable: true,
        rows: Mutex::new(vec![row(1, "completed"), row(2, "aborted")]),
        ..Told::default()
    });
    let (_bus, _server, client) = with_service(told).await;
    let proxy = PrintingProxy::new(&client).await.unwrap();
    let Event::Jobs(rows) = read(&proxy).await else {
        panic!("no jobs")
    };
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [2, 1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn cups_that_does_not_answer_the_service_is_told_as_that() {
    let (_bus, _server, client) = with_service(Arc::new(Told::default())).await;
    let proxy = PrintingProxy::new(&client).await.unwrap();
    assert!(matches!(read(&proxy).await, Event::CupsDown));
}

#[tokio::test(flavor = "multi_thread")]
async fn no_service_on_the_bus_is_told_as_that_and_not_as_cups() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    let proxy = PrintingProxy::new(&client).await.unwrap();
    assert!(matches!(read(&proxy).await, Event::Missing));
    assert_eq!(act(&proxy, Action::Cancel, &pin(1)).await, Answer::Missing);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_action_goes_to_the_service_with_the_pin() {
    let told = Arc::new(Told {
        reachable: true,
        ..Told::default()
    });
    let (_bus, _server, client) = with_service(told.clone()).await;
    let proxy = PrintingProxy::new(&client).await.unwrap();
    for (action, word) in [
        (Action::Cancel, "cancel"),
        (Action::Hold, "hold"),
        (Action::Release, "release"),
        (Action::Retry, "retry"),
    ] {
        assert_eq!(act(&proxy, action, &pin(7)).await, Answer::Done(action));
        let sent = told.acts.lock().unwrap().pop().unwrap();
        assert_eq!(sent, (word.into(), "Office".into(), 7, "urn:uuid:7".into()));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_service_refuses_is_told_in_the_words_of_the_box() {
    for (refuse, expected) in [
        ("missing", Answer::Changed),
        ("changed", Answer::Changed),
        ("failed", Answer::Failed),
    ] {
        let told = Arc::new(Told {
            reachable: true,
            refuse: Some(refuse),
            ..Told::default()
        });
        let (_bus, _server, client) = with_service(told).await;
        let proxy = PrintingProxy::new(&client).await.unwrap();
        assert_eq!(
            act(&proxy, Action::Cancel, &pin(1)).await,
            expected,
            "{refuse}"
        );
    }
}

pub(super) fn next(told: &Receiver<Event>) -> Option<Event> {
    told.recv_timeout(Duration::from_secs(5)).ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn it_reads_to_begin_with_again_at_each_signal_and_answers_what_is_asked() {
    let told = Arc::new(Told {
        reachable: true,
        rows: Mutex::new(vec![row(1, "pending")]),
        ..Told::default()
    });
    let (_bus, server, client) = with_service(told.clone()).await;
    let (events, heard) = channel();
    let (acts, mut wanted) = unbounded_channel();
    let serving = tokio::spawn(async move {
        let tell = move |event| {
            let _ = events.send(event);
        };
        serve(&client, &client, &tell, &mut wanted).await;
    });
    assert!(matches!(next(&heard), Some(Event::Jobs(rows)) if rows.len() == 1));

    *told.rows.lock().unwrap() = vec![row(1, "pending"), row(2, "pending")];
    // The service says it changed: the box is listening only some moments after it began.
    let mut again = None;
    for _ in 0..40 {
        server
            .emit_signal(
                Option::<&str>::None,
                PATH,
                "org.sysdeck.Printing1",
                "JobsChanged",
                &(),
            )
            .await
            .unwrap();
        if let Ok(event) = heard.recv_timeout(Duration::from_millis(250)) {
            again = Some(event);
            break;
        }
    }
    assert!(matches!(again, Some(Event::Jobs(rows)) if rows.len() == 2));

    acts.send(Act::Do(Action::Hold, pin(1))).unwrap();
    let answered = loop {
        match next(&heard) {
            Some(Event::Answered(answer)) => break answer,
            Some(_) => {}
            None => panic!("no answer"),
        }
    };
    assert_eq!(answered, Answer::Done(Action::Hold));
    assert_eq!(told.acts.lock().unwrap().len(), 1);
    acts.send(Act::Quit).unwrap();
    tokio::time::timeout(Duration::from_secs(5), serving)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_box_without_the_service_says_so_and_waits_to_be_closed() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    let (events, heard) = channel();
    let (acts, mut wanted) = unbounded_channel();
    let serving = tokio::spawn(async move {
        let tell = move |event| {
            let _ = events.send(event);
        };
        serve(&client, &client, &tell, &mut wanted).await;
    });
    assert!(matches!(next(&heard), Some(Event::Missing)));
    assert!(!serving.is_finished(), "it stays until the box is closed");
    acts.send(Act::Quit).unwrap();
    tokio::time::timeout(Duration::from_secs(5), serving)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_answers_with_an_error_is_cups_not_answering_and_not_a_missing_service() {
    for fails in ["status", "list"] {
        let told = Arc::new(Told {
            reachable: true,
            fails: Some(fails),
            ..Told::default()
        });
        let (_bus, _server, client) = with_service(told).await;
        let proxy = PrintingProxy::new(&client).await.unwrap();
        assert!(matches!(read(&proxy).await, Event::CupsDown), "{fails}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_nothing_to_read_from_the_box_waits_for_the_user_to_close_it() {
    let (acts, mut wanted) = unbounded_channel();
    let waiting = tokio::spawn(async move { wait_for_quit(&mut wanted).await });
    acts.send(Act::Do(Action::Cancel, pin(1))).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!waiting.is_finished(), "an action is not a reason to go");
    acts.send(Act::Quit).unwrap();
    tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap();
}
