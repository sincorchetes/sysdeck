//! Who the agent answers (finding A-60 of the audit of 2026-12-29): BlueZ, about the device being
//! paired, while it is; nobody else.

use std::time::Duration;

use super::pairing_flow_tests::{WAIT, serve};
use super::*;
use crate::{
    agent::{Answer, Ask, PATH},
    fake::{Fake, NEW, Scenario},
};

/// The agent of `bluez`, as `caller` reaches it.
async fn agent_of(bluez: &Bluez, caller: zbus::Connection) -> Proxy<'static> {
    let us = bluez.connection.unique_name().unwrap().to_string();
    Proxy::new(&caller, us, PATH, "org.bluez.Agent1")
        .await
        .unwrap()
}

async fn pin_from(agent: &Proxy<'_>, device: &str) -> zbus::Result<String> {
    let device = ObjectPath::try_from(device).unwrap();
    agent.call("RequestPinCode", &(device,)).await
}

#[tokio::test]
async fn a_question_that_is_not_from_bluez_or_not_of_the_pairing_is_refused() {
    let fake = Fake::pairing(None, Scenario::Confirm(1)).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    let asked = serve(&bluez, Some(Answer::Pin("1234".into())), WAIT).await;
    // Not BlueZ, while it pairs or not.
    let stranger = agent_of(&bluez, fake.bus.connect().await).await;
    bluez.set_pairing(Some(NEW));
    assert!(pin_from(&stranger, NEW).await.is_err());
    // BlueZ, but of no pairing, or of another device.
    let as_bluez = agent_of(&bluez, fake.connection()).await;
    bluez.set_pairing(None);
    assert!(pin_from(&as_bluez, NEW).await.is_err());
    bluez.set_pairing(Some("/org/bluez/hci0/dev_00_00_00_00_00_09"));
    assert!(pin_from(&as_bluez, NEW).await.is_err());
    assert!(
        asked.lock().unwrap().is_empty(),
        "the user was asked nothing"
    );
    // BlueZ, of the pairing going on.
    bluez.set_pairing(Some(NEW));
    assert_eq!(pin_from(&as_bluez, NEW).await.unwrap(), "1234");
}

#[tokio::test]
async fn what_is_shown_and_the_cancel_come_only_from_bluez_while_it_pairs() {
    let fake = Fake::pairing(None, Scenario::Confirm(1)).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    let asked = serve(&bluez, None, WAIT).await;
    let device = ObjectPath::try_from(NEW).unwrap();
    let stranger = agent_of(&bluez, fake.bus.connect().await).await;
    let as_bluez = agent_of(&bluez, fake.connection()).await;
    bluez.set_pairing(Some(NEW));
    let shown = stranger
        .call::<_, _, ()>("DisplayPinCode", &(device.clone(), "0000"))
        .await;
    assert!(shown.is_err());
    let () = stranger.call("Cancel", &()).await.unwrap();
    // A while for whatever was sent to the panel's side to arrive.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(asked.lock().unwrap().is_empty(), "nothing from a stranger");

    let () = as_bluez
        .call("DisplayPinCode", &(device, "4321"))
        .await
        .unwrap();
    let () = as_bluez.call("Cancel", &()).await.unwrap();
    bluez.set_pairing(None);
    let () = as_bluez.call("Cancel", &()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let asked = asked.lock().unwrap();
    assert!(
        matches!(&asked[..], [Ask::ShowPin { pin, .. }, Ask::Cancel] if pin == "4321"),
        "{asked:?}"
    );
}
