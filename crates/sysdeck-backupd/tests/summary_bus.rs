//! `Summary` on a private bus: it asks nobody, is not noted, says only numbers, and is kept a moment.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use common::*;
use sysdeck_authz::AuthError;
use sysdeck_core::backups::{
    BACKUPS_NAME, BACKUPS_PATH,
    summary::{Health, Maintenance, Summary, Wire},
};

async fn ask(client: &zbus::Connection) -> Wire {
    client
        .call_method(
            Some(BACKUPS_NAME),
            BACKUPS_PATH,
            Some("org.sysdeck.Backups1"),
            "Summary",
            &(),
        )
        .await
        .unwrap()
        .body()
        .deserialize::<Wire>()
        .unwrap()
}

async fn summary(rig: &Rig) -> Wire {
    ask(&rig.client).await
}

fn said() -> Summary {
    Summary {
        health: Health::Warn,
        running: true,
        oldest_good_seconds: Some(7200),
        sources: 3,
        late: 1,
        failing: 0,
        offline: 1,
        never: 1,
        maintenance: Maintenance::Interrupted,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_summary_is_said_as_numbers_to_anybody_and_is_read_back_whole() {
    let mut machine = Machine::new();
    machine.summary = said();
    // Polkit would refuse everything: the summary does not ask it.
    let rig = rig(machine, Err(AuthError::NotAuthorized)).await;
    let wire = summary(&rig).await;
    assert_eq!(wire, (2, true, true, 7200, 3, 1, 0, 1, 1, 2));
    assert_eq!(Summary::from_wire(wire), Ok(said()));
    assert!(
        asked(&rig).is_empty(),
        "nobody was asked: {:?}",
        asked(&rig)
    );
    assert!(
        rig.lines.0.lock().unwrap().is_empty(),
        "and nothing is noted: it is asked every minute by each session"
    );
    assert_eq!(
        *rig.machine.list_reads.lock().unwrap(),
        0,
        "the list of root's is not read for the caller"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_summary_is_kept_for_a_moment_so_that_asking_often_costs_one_reading() {
    let rig = rig(Machine::new(), Ok(())).await;
    for _ in 0..5 {
        summary(&rig).await;
    }
    assert_eq!(*rig.machine.summaries.lock().unwrap(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_summary_that_is_not_kept_any_more_is_read_again() {
    let rig = rig_keeping(Machine::new(), Ok(()), Some(Duration::ZERO)).await;
    for _ in 0..3 {
        summary(&rig).await;
    }
    assert_eq!(*rig.machine.summaries.lock().unwrap(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn callers_that_come_together_share_one_reading() {
    let rig = rig(Machine::new(), Ok(())).await;
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let client = rig.client.clone();
            tokio::spawn(async move { ask(&client).await })
        })
        .collect();
    let mut all = Vec::new();
    for handle in handles {
        all.push(handle.await.unwrap());
    }
    assert!(all.iter().all(|w| *w == all[0]));
    assert_eq!(*rig.machine.summaries.lock().unwrap(), 1);
}
