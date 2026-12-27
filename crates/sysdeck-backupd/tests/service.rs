//! The service on a private bus, with polkit scripted and a machine of its own behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_authz::{AuthError, testing::assert_told};
use sysdeck_backup_wire::{Beginning, Refusal};
use sysdeck_backupd::runs::Unreachable;
use sysdeck_core::backups::{ACTION_BACKUPS_READ, ACTION_BACKUPS_RUN};

const POLICY: &str = include_str!("../../../data/polkit/org.sysdeck.policy");

#[tokio::test(flavor = "multi_thread")]
async fn a_volume_on_the_list_that_polkit_allows_starts_a_run_and_is_noted() {
    let rig = rig(Machine::new(), Ok(())).await;
    assert_eq!(
        run_now(&rig, "vg0/data", false).await.unwrap(),
        "started 00000000000000ab"
    );
    assert_eq!(
        run_now(&rig, "vg0/home", true).await.unwrap(),
        "started 00000000000000ab"
    );
    assert_eq!(
        asked(&rig),
        [
            (ACTION_BACKUPS_RUN.to_owned(), false),
            (ACTION_BACKUPS_RUN.to_owned(), true)
        ]
    );
    let data = [("run", "a copy of vg0/data")];
    assert_told(&rig.told, 0, &data, POLICY, ACTION_BACKUPS_RUN);
    let home = [("run", "a copy of vg0/home")];
    assert_told(&rig.told, 1, &home, POLICY, ACTION_BACKUPS_RUN);
    let started: Vec<String> = rig
        .machine
        .started
        .lock()
        .unwrap()
        .iter()
        .map(|r| r.encode())
        .collect();
    assert_eq!(
        started,
        ["cycle vg=vg0 lv=data\n", "cycle vg=vg0 lv=home\n"]
    );
    let lines = rig.lines.0.lock().unwrap();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("backups run vg0/data"), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_polkit_never_reaches_the_list_or_the_run_and_is_noted() {
    let rig = rig(Machine::new(), Err(AuthError::NotAuthorized)).await;
    assert!(run_now(&rig, "vg0/data", true).await.is_err());
    assert!(call(&rig, "Sweep", true).await.is_err());
    assert!(call(&rig, "Status", true).await.is_err());
    assert!(rig.machine.started.lock().unwrap().is_empty());
    assert_eq!(
        *rig.machine.list_reads.lock().unwrap(),
        0,
        "the list is not read for someone who may not ask"
    );
    let lines = rig.lines.0.lock().unwrap();
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|l| l.contains("refused")), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_a_volume_is_refused_before_polkit_is_asked() {
    let rig = rig(Machine::new(), Ok(())).await;
    for bad in [
        "",
        "vg0",
        "vg0/",
        "/data",
        "vg0/a/b",
        "../x",
        "vg0/..",
        "vg0/data;rm",
        "-vg/data",
        "vg0/da ta",
        "vg0/data\n",
        "vg0 /data",
    ] {
        assert!(run_now(&rig, bad, false).await.is_err(), "{bad:?}");
    }
    assert!(rig.questions.lock().unwrap().is_empty());
    assert!(rig.machine.started.lock().unwrap().is_empty());
    assert_eq!(rig.lines.0.lock().unwrap().len(), 12, "each is noted");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_volume_that_is_not_on_the_list_is_refused_after_polkit_and_no_run_is_asked() {
    let rig = rig(Machine::new(), Ok(())).await;
    let error = run_now(&rig, "vg0/secrets", false).await.unwrap_err();
    assert!(error.contains("not on the list"), "{error}");
    assert_eq!(asked(&rig).len(), 1, "polkit came first");
    assert!(rig.machine.started.lock().unwrap().is_empty());
    let mut broken = Machine::new();
    broken.volumes = Err(Unreachable);
    let rig = self::rig(broken, Ok(())).await;
    assert!(
        run_now(&rig, "vg0/data", false)
            .await
            .unwrap_err()
            .contains("cannot be read")
    );
    assert!(rig.machine.started.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_does_not_begin_says_why_in_words_and_not_what_the_run_said() {
    for (began, word) in [
        (Ok(Beginning::Not(Refusal::Refused)), "refused it"),
        (Ok(Beginning::Not(Refusal::Busy)), "is busy"),
        (Ok(Beginning::Not(Refusal::Failed)), "did not begin"),
        (Err(Unreachable), "did not begin"),
    ] {
        let mut machine = Machine::new();
        machine.began = began;
        let rig = rig(machine, Ok(())).await;
        let error = run_now(&rig, "vg0/data", false).await.unwrap_err();
        assert!(error.contains(word), "{error}");
        assert!(!error.contains("started"), "{error}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_status_is_the_volumes_and_the_runs_for_who_may_read() {
    let rig = rig(Machine::new(), Ok(())).await;
    let reply = call(&rig, "Status", false).await.unwrap();
    let lines: Vec<String> = reply.body().deserialize().unwrap();
    assert_eq!(
        lines,
        [
            "volume vg0/data",
            "volume vg0/home",
            "calendar vg0/data state=new late=no ok=- failed=- last=- next=now",
            "run 00000000000000ab alive"
        ]
    );
    assert_eq!(asked(&rig), [(ACTION_BACKUPS_READ.to_owned(), false)]);
    let mut broken = Machine::new();
    broken.volumes = Err(Unreachable);
    let rig = self::rig(broken, Ok(())).await;
    assert!(call(&rig, "Status", false).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sweep_is_asked_as_a_run_is_and_says_only_counts() {
    let rig = rig(Machine::new(), Ok(())).await;
    let reply = call(&rig, "Sweep", true).await.unwrap();
    assert_eq!(
        reply.body().deserialize::<String>().unwrap(),
        "removed=1 unmounted=1 kept=0 failed=0 lookalikes=0 journals=1"
    );
    assert_eq!(asked(&rig), [(ACTION_BACKUPS_RUN.to_owned(), true)]);
    let sweep = [("run", "a sweep of what earlier runs left")];
    assert_told(&rig.told, 0, &sweep, POLICY, ACTION_BACKUPS_RUN);
    let mut broken = Machine::new();
    broken.sweep = Err(Unreachable);
    let rig = self::rig(broken, Ok(())).await;
    assert!(call(&rig, "Sweep", false).await.is_err());
}
