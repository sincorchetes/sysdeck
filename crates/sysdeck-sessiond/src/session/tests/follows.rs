//! The loop itself: the machine is looked at when UPower says the charge changed, and only then.

use std::{collections::HashMap, time::Duration};

use sysdeck_testutil::TempDir;
use zbus::Variant;

use super::*;
use crate::choices::Choices;

/// How often these tests look at the choices.
const TICK: Duration = Duration::from_millis(50);
/// Long enough for a signal on a private bus, short enough for a test that waits for nothing.
const SETTLE: Duration = Duration::from_millis(300);

fn suspend_when_low(folder: &TempDir) -> Choices {
    let path = folder.path().join("config.toml");
    fs_write(&path, "[session_power]\nlow_battery = \"suspend\"\n");
    Choices::over(Some(sysdeck_core::config::Store::at(path)), None)
}

fn fs_write(path: &std::path::Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

/// Follows the machine in a task of its own, once the first look is done.
async fn following(
    session: Session,
    machine: &Shared,
    choices: Choices,
) -> tokio::task::JoinHandle<()> {
    let task = tokio::spawn(async move {
        let (mut session, mut choices) = (session, choices);
        let _ = session.run(&mut choices, None).await;
    });
    until(|| machine.lock().unwrap().charge_reads > 0).await;
    task
}

async fn until(done: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the loop never got there");
}

async fn battery_says(server: &Connection, names: &[&str]) {
    let changed: HashMap<&str, Variant<'_>> =
        names.iter().map(|n| (*n, Variant::from(1.0))).collect();
    let empty: Vec<&str> = Vec::new();
    server
        .emit_signal(
            None::<&str>,
            BATTERY_PATH,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(DEVICE, changed, empty),
        )
        .await
        .unwrap();
}

fn reads(machine: &Shared) -> usize {
    machine.lock().unwrap().charge_reads
}

#[tokio::test(flavor = "multi_thread")]
async fn a_battery_that_runs_low_while_followed_suspends() {
    let (session, machine, server, _bus) = fake().await;
    let folder = TempDir::new("follows");
    let task = following(session, &machine, suspend_when_low(&folder)).await;

    machine.lock().unwrap().percentage = 10.0;
    battery_says(&server, &["Percentage"]).await;

    until(|| calls(&machine).iter().any(|c| c == "Suspend false")).await;
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_else_the_battery_says_does_not_wake_the_service_to_look() {
    let (session, machine, server, _bus) = fake().await;
    let folder = TempDir::new("follows");
    let task = following(session, &machine, suspend_when_low(&folder)).await;
    let before = reads(&machine);

    battery_says(&server, &["Energy", "TimeToEmpty"]).await;
    battery_says(&server, &["Percentage"]).await;

    // Signals come in order: had the first been looked at, the second would make it two.
    until(|| reads(&machine) > before).await;
    tokio::time::sleep(SETTLE).await;
    assert_eq!(reads(&machine), before + 1);
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tick_looks_at_the_machine_only_when_the_choices_changed() {
    let (session, machine, _server, _bus) = fake().await;
    let folder = TempDir::new("follows");
    let choices = suspend_when_low(&folder);
    let task = following(session.looking_every(TICK), &machine, choices).await;
    let before = reads(&machine);

    tokio::time::sleep(TICK * 6).await;
    assert_eq!(reads(&machine), before, "the choices did not change");

    let path = folder.path().join("config.toml");
    fs_write(&path, "[session_power]\nlow_battery = \"hibernate\"\n");
    until(|| reads(&machine) > before).await;
    task.abort();
}
