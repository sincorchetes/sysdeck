//! The source against the real PackageKit daemon with its `dummy` backend, from the panel's side:
//! through the job, as the panel uses it. Where user namespaces are not allowed the daemon is not
//! tried (see `sysdeck_testutil::RealPackageKit`).

use std::{sync::Arc, time::Duration};

use sysdeck_packagekit::{Exit, Info, Plan, Restart};
use sysdeck_panel::{Outbox, Update as Told};
use sysdeck_testutil::{PrivateBus, RealPackageKit, serve_polkit};
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::{
    ID,
    job::{self, Message, Request, Work},
    model::worst_restart,
};

async fn started() -> Option<(PrivateBus, RealPackageKit, Live)> {
    let bus = PrivateBus::start();
    let daemon = RealPackageKit::start(&bus).await?;
    let live = Live::on(bus.connect().await);
    Some((bus, daemon, live))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_updates_come_at_once_and_what_each_is_about_when_asked() {
    let Some((_bus, _daemon, live)) = started().await else {
        return;
    };
    let daemon = live.daemon().await.unwrap();
    assert_eq!(daemon.backend, "dummy");
    assert!(daemon.declarative(), "the development shell is NixOS");

    let mut updates = live.updates().await.unwrap();
    assert_eq!(updates.len(), 3);
    assert!(updates.iter().all(|u| u.detail.is_none()));
    for update in &mut updates {
        update.detail = live.detail(update.id().clone()).await.unwrap();
    }
    let kernel = updates.iter().find(|u| u.id().name() == "kernel").unwrap();
    assert_eq!(kernel.package.info, Info::Bugfix);
    assert_eq!(kernel.restart(), Restart::System);
    assert!(kernel.is_security(), "it names a CVE");
    assert_eq!(worst_restart(&updates), (Restart::System, false));
    let powertop = updates
        .iter()
        .find(|u| u.id().name() == "powertop")
        .unwrap();
    assert!(!powertop.is_security());
    assert!(updates.iter().all(|u| u.detail.is_some()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plan_is_made_without_a_password_and_counts_what_would_change() {
    let Some((_bus, _daemon, live)) = started().await else {
        return;
    };
    let ids: Vec<_> = live
        .updates()
        .await
        .unwrap()
        .iter()
        .map(|u| u.id().clone())
        .collect();
    let plan = Plan::of(&live.plan(ids).await.unwrap());
    assert!(plan.updating >= 1, "{plan:?}");
    assert!(!plan.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn through_the_job_a_panel_reads_and_updates_with_polkits_yes() {
    let Some((bus, _daemon, live)) = started().await else {
        return;
    };
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let (requests, request_rx) = mpsc::channel(8);
    let (tx, mut told) = mpsc::channel::<Told>(64);
    tokio::spawn(job::run(Arc::new(live), request_rx, Outbox::new(ID, tx)));
    let mut next = async || {
        let update = timeout(Duration::from_secs(60), told.recv())
            .await
            .unwrap()
            .unwrap();
        *update.message.downcast::<Message>().unwrap()
    };

    requests.send(Request::Read).await.unwrap();
    assert!(matches!(next().await, Message::Daemon(Ok(_))));
    let Message::Updates(Ok(updates)) = next().await else {
        panic!("the updates were expected");
    };
    assert!(matches!(next().await, Message::Offline(Ok(_))));
    let ids: Vec<_> = updates.iter().map(|u| u.id().clone()).collect();

    requests.send(Request::Apply(ids)).await.unwrap();
    loop {
        match next().await {
            Message::Event(_) => {}
            Message::Done { work, result } => {
                assert_eq!(work, Work::Update);
                assert_eq!(result.unwrap().exit, Exit::Success);
                break;
            }
            other => panic!("unexpected: {other:?}"),
        }
    }
    assert!(matches!(next().await, Message::Updates(Ok(_))));
    assert!(!asked.lock().unwrap().is_empty(), "polkit was asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_yes_from_polkit_the_change_ends_failed_with_packagekits_words() {
    let Some((_bus, _daemon, live)) = started().await else {
        return;
    };
    let (requests, request_rx) = mpsc::channel(8);
    let (tx, mut told) = mpsc::channel::<Told>(64);
    tokio::spawn(job::run(Arc::new(live), request_rx, Outbox::new(ID, tx)));
    requests.send(Request::Refresh).await.unwrap();
    let message = loop {
        let update = timeout(Duration::from_secs(60), told.recv())
            .await
            .unwrap()
            .unwrap();
        match *update.message.downcast::<Message>().unwrap() {
            Message::Event(_) => {}
            other => break other,
        }
    };
    let Message::Done { result, .. } = message else {
        panic!("the end was expected: {message:?}");
    };
    let finished = result.unwrap();
    assert_eq!(finished.exit, Exit::Failed);
    assert!(finished.error.unwrap().contains("authentication"));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_packagekit_the_source_says_it_is_unavailable() {
    let bus = PrivateBus::start();
    let live = Live::on(bus.connect().await);
    assert_eq!(
        live.daemon().await,
        Err(sysdeck_packagekit::Error::Unavailable)
    );
}
