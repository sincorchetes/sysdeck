//! Reading the state and the keys that act on a modem, against the fake NetworkManager and
//! ModemManager.

use sysdeck_core::gsm_profile::GsmProfile;

use super::*;
use crate::{
    fake::{Fake, GSM_PROFILE, LOCKED, MODEM, SIM0, SIM1},
    model::{LinkState, Pin, Technology},
};

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

async fn snapshot(fake: &Fake) -> Snapshot {
    client(fake).await.snapshot().await.unwrap()
}

fn modem<'a>(snapshot: &'a Snapshot, path: &str) -> &'a Modem {
    snapshot.modems.iter().find(|m| m.path == path).expect(path)
}

#[tokio::test]
async fn only_modems_are_listed_the_connected_one_first() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let names: Vec<_> = snapshot.modems.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        ["Quectel EC25", "Quectel EG06"],
        "Ethernet is left out"
    );
}

#[tokio::test]
async fn a_modem_says_what_modemmanager_knows_and_its_address() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let connected = modem(&snapshot, MODEM);
    assert_eq!(connected.state, LinkState::Connected);
    assert_eq!(connected.operator.as_deref(), Some("Orange"));
    assert_eq!(
        (connected.technology, connected.signal),
        (Technology::Lte, Some(77))
    );
    assert_eq!(
        (connected.lock, connected.sim.as_deref()),
        (Lock::None, Some(SIM0))
    );
    assert_eq!(connected.addresses, ["10.64.0.2/24"]);
}

#[tokio::test]
async fn a_modem_whose_sim_wants_its_pin_says_so() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let locked = modem(&snapshot, LOCKED);
    assert_eq!(
        (locked.lock, locked.sim.as_deref()),
        (Lock::Pin, Some(SIM1))
    );
    assert_eq!(locked.state, LinkState::Disconnected);
    assert!(locked.addresses.is_empty());
}

#[tokio::test]
async fn only_mobile_broadband_profiles_are_listed_without_their_secrets() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    assert_eq!(snapshot.profiles.len(), 1, "the VPN profile is left out");
    let profile = &snapshot.profiles[0];
    assert_eq!(profile.path, GSM_PROFILE);
    let expected = GsmProfile {
        name: "Orange".into(),
        apn: "orange.es".into(),
        username: "orange".into(),
        password: None,
        pin: None,
        home_only: true,
        number: "*98#".into(),
    };
    assert_eq!(profile.gsm, expected);
}

#[tokio::test]
async fn without_networkmanager_it_says_so() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.snapshot().await, Err(Failure::Unavailable));
}

#[tokio::test]
async fn connecting_uses_the_profile_on_the_device_and_disconnecting_takes_it_down() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let connect = Command::Connect {
        device: MODEM.into(),
        profile: GSM_PROFILE.into(),
    };
    assert_eq!(nm.run(&connect).await, Ok(Reply::Done));
    assert_eq!(
        nm.run(&Command::Disconnect {
            device: MODEM.into()
        })
        .await,
        Ok(Reply::Done)
    );
    assert_eq!(
        fake.log(),
        [
            format!("Activate {GSM_PROFILE} {MODEM} /"),
            "Disconnect cdc-wdm0".to_owned()
        ]
    );
}

#[tokio::test]
async fn a_path_outside_networkmanager_is_never_called() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let outside = "/org/bluez/hci0";
    assert!(
        nm.run(&Command::Disconnect {
            device: outside.into()
        })
        .await
        .is_err()
    );
    let connect = Command::Connect {
        device: outside.into(),
        profile: GSM_PROFILE.into(),
    };
    assert!(nm.run(&connect).await.is_err());
    let connect = Command::Connect {
        device: MODEM.into(),
        profile: outside.into(),
    };
    assert!(nm.run(&connect).await.is_err());
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn the_pin_goes_to_the_sim_and_only_a_sim_of_modemmanager_gets_it() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let unlock = |sim: &str| Command::Unlock {
        sim: sim.into(),
        pin: Pin::new("1234").unwrap(),
    };
    assert_eq!(nm.run(&unlock(SIM1)).await, Ok(Reply::Done));
    assert_eq!(fake.log(), ["SendPin length=4"], "how long, never what");
    assert!(nm.run(&unlock("/org/bluez/hci0")).await.is_err());
    assert!(nm.run(&unlock(MODEM)).await.is_err());
    assert_eq!(fake.log().len(), 1);
}
