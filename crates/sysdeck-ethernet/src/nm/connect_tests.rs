//! Connecting an interface, against the fake NetworkManager and on its own.

use super::{connect::new_profile, *};
use crate::fake::{ETH0, ETH1, Fake, PROFILE};

async fn run(fake: &Fake, command: Command) -> Result<(), String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
        .map(|_| ())
}

fn connect(interface: &str, profile: Option<&str>) -> Command {
    Command::Connect {
        interface: interface.into(),
        name: "eth1".into(),
        profile: profile.map(str::to_owned),
    }
}

#[tokio::test]
async fn a_saved_profile_is_activated_on_the_interface() {
    let fake = Fake::start().await;
    run(&fake, connect(ETH0, Some(PROFILE))).await.unwrap();
    assert_eq!(fake.log(), [format!("Activate {PROFILE} {ETH0} /")]);
}

#[tokio::test]
async fn without_a_profile_a_new_one_tied_to_the_interface_is_made() {
    let fake = Fake::start().await;
    run(&fake, connect(ETH1, None)).await.unwrap();
    assert_eq!(fake.log(), [format!("Add eth1 802-3-ethernet eth1 {ETH1}")]);
}

#[tokio::test]
async fn a_path_outside_networkmanager_is_never_called() {
    let fake = Fake::start().await;
    let outside = "/org/bluez/hci0";
    for command in [connect(outside, None), connect(ETH0, Some(outside))] {
        let error = run(&fake, command).await.unwrap_err();
        assert!(error.contains("not a NetworkManager object"), "{error}");
    }
    assert!(fake.log().is_empty());
}

#[test]
fn the_new_profile_takes_the_name_of_the_interface_cleaned() {
    let profile = new_profile("eth\x1b0");
    let id: &str = (&profile["connection"]["id"]).try_into().unwrap();
    assert_eq!(id, "eth?0");
    assert!(profile.contains_key("802-3-ethernet"));
}
