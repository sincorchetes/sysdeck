use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{StreamExt, future::BoxFuture};
use sysdeck_ipp::{JobState, PrinterState};
use sysdeck_owners::{Denied, Everyone};
use sysdeck_testutil::PrivateBus;
use tokio::sync::mpsc;
use zbus::{Connection, Proxy};

use super::*;
use crate::{
    follow::refresh,
    settings::{Defaults, Settings, Titles},
    testing::{Fake, USER, job, printer},
};

pub(super) struct Nobody;

impl Owners for Nobody {
    fn check(&self, _: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Err(Denied::NotOwner("/home/user/python3".into())) })
    }
}

pub(super) struct Rig {
    _bus: PrivateBus,
    server: Connection,
    fake: Arc<Fake>,
    wake: Arc<Notify>,
    pub(super) titles: Titles,
    pub(super) client: Proxy<'static>,
}

async fn rig(owners: Arc<dyn Owners>) -> Rig {
    rig_reading(owners, Arc::new(Defaults)).await
}

pub(super) async fn rig_reading(owners: Arc<dyn Owners>, settings: Arc<dyn Settings>) -> Rig {
    let bus = PrivateBus::start();
    let fake = Arc::new(Fake::with(
        vec![printer("Office", PrinterState::Idle, &[])],
        vec![
            job(1, "urn:uuid:a", "Office", JobState::Pending, &[]),
            job(2, "urn:uuid:b", "Office", JobState::Completed, &[]),
            job(3, "urn:uuid:c", "Office", JobState::Aborted, &[]),
        ],
    ));
    let state = Arc::new(Mutex::new(State::default()));
    refresh(fake.as_ref(), USER, &state);
    let wake = Arc::new(Notify::new());
    let server = bus.connect().await;
    let runtime = tokio::runtime::Handle::current();
    let choices = Choices::new(settings);
    let titles = choices.titles();
    let service = Service::new(
        state,
        owners,
        fake.clone(),
        USER.into(),
        wake.clone(),
        runtime,
        choices,
    );
    server.object_server().at(PATH, service).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let client = Proxy::new(&bus.connect().await, NAME, PATH, NAME)
        .await
        .unwrap();
    Rig {
        _bus: bus,
        server,
        fake,
        wake,
        titles,
        client,
    }
}

pub(super) fn name(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, _, _) => name.to_string(),
        other => format!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owners_read_the_status_the_printers_and_the_jobs() {
    let rig = rig(Arc::new(Everyone)).await;
    let status: Status = rig.client.call("Status", &()).await.unwrap();
    assert_eq!(status, (true, 1, 1, 0, 0, false));
    let printers: Vec<PrinterRow> = rig.client.call("ListPrinters", &()).await.unwrap();
    let details: Vec<PrinterDetail> = rig.client.call("ListPrinterDetails", &()).await.unwrap();
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].0, "Office");
    assert_eq!(printers[0].0, "Office");
    let jobs: Vec<JobRow> = rig.client.call("ListJobs", &()).await.unwrap();
    assert_eq!(jobs.iter().map(|row| row.0).collect::<Vec<_>>(), [3, 2, 1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_an_owner_is_answered_not_owner_to_every_method() {
    let rig = rig(Arc::new(Nobody)).await;
    for method in ["Status", "ListPrinters", "ListPrinterDetails", "ListJobs"] {
        let error = rig.client.call::<_, _, ()>(method, &()).await.unwrap_err();
        assert_eq!(
            name(&error),
            "org.sysdeck.Printing1.Error.NotOwner",
            "{method}"
        );
    }
    for method in ["Cancel", "Hold", "Release", "Retry"] {
        let error = rig
            .client
            .call::<_, _, ()>(method, &("Office", 1_u32, "urn:uuid:a"))
            .await
            .unwrap_err();
        assert_eq!(
            name(&error),
            "org.sysdeck.Printing1.Error.NotOwner",
            "{method}"
        );
    }
    assert!(rig.fake.acted.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_action_is_done_when_the_job_is_the_one_that_was_shown_and_it_wakes_the_reader() {
    let rig = rig(Arc::new(Everyone)).await;
    let () = rig
        .client
        .call("Cancel", &("Office", 1_u32, "urn:uuid:a"))
        .await
        .unwrap();
    assert_eq!(*rig.fake.acted.lock().unwrap(), [(Action::Cancel, 1)]);
    tokio::time::timeout(Duration::from_secs(2), rig.wake.notified())
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_action_on_another_job_is_changed_and_one_on_no_job_is_missing() {
    let rig = rig(Arc::new(Everyone)).await;
    let changed = rig
        .client
        .call::<_, _, ()>("Cancel", &("Office", 1_u32, "urn:uuid:zzz"))
        .await;
    assert_eq!(
        name(&changed.unwrap_err()),
        "org.sysdeck.Printing1.Error.Changed"
    );
    let missing = rig
        .client
        .call::<_, _, ()>("Cancel", &("Office", 9_u32, "urn:uuid:a"))
        .await;
    assert_eq!(
        name(&missing.unwrap_err()),
        "org.sysdeck.Printing1.Error.Missing"
    );
    let wrong_state = rig
        .client
        .call::<_, _, ()>("Release", &("Office", 1_u32, "urn:uuid:a"))
        .await;
    assert_eq!(
        name(&wrong_state.unwrap_err()),
        "org.sysdeck.Printing1.Error.Changed"
    );
    assert!(rig.fake.acted.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_cups_is_failed() {
    let rig = rig(Arc::new(Everyone)).await;
    rig.fake
        .down
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let failed = rig
        .client
        .call::<_, _, ()>("Cancel", &("Office", 1_u32, "urn:uuid:a"))
        .await;
    assert_eq!(
        name(&failed.unwrap_err()),
        "org.sysdeck.Printing1.Error.Failed"
    );
}

async fn told(stream: &mut zbus::proxy::SignalStream<'_>) -> bool {
    tokio::time::timeout(Duration::from_millis(800), stream.next())
        .await
        .is_ok_and(|signal| signal.is_some())
}

#[tokio::test(flavor = "multi_thread")]
async fn only_what_changed_is_announced_and_with_no_data() {
    let rig = rig(Arc::new(Everyone)).await;
    let mut jobs = rig.client.receive_signal("JobsChanged").await.unwrap();
    let mut printers = rig.client.receive_signal("PrintersChanged").await.unwrap();
    let (send, receive) = mpsc::unbounded_channel();
    tokio::spawn(announce(rig.server.clone(), receive));
    send.send(Change {
        jobs: true,
        printers: false,
    })
    .unwrap();
    assert!(told(&mut jobs).await);
    assert!(!told(&mut printers).await);
    send.send(Change {
        jobs: false,
        printers: true,
    })
    .unwrap();
    assert!(told(&mut printers).await);
    assert!(!told(&mut jobs).await);
}
