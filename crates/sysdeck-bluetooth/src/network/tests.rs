//! Sharing the connection and using the network of a phone, against a fake BlueZ and a
//! fake NetworkManager on the same private bus.

use super::*;
use crate::fake::{ADAPTER, BRIDGE_DEVICE, Fake, PHONE_ADDRESS, PHONE_DEVICE, serve_nm};

const NAME: &str = "Phone";

#[tokio::test]
async fn nothing_is_shared_until_it_is_started() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let connection = fake.bus.connect().await;
    assert!(!Network::new(&connection).sharing().await);
}

#[tokio::test]
async fn sharing_makes_the_bridge_brings_it_up_and_tells_bluez_to_use_it() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let connection = fake.bus.connect().await;
    let network = Network::new(&connection);
    network.start_sharing(ADAPTER).await.unwrap();
    assert_eq!(
        fake.log(),
        [
            "AddConnection bridge sysdeck Bluetooth sharing shared".to_owned(),
            "Activate /org/freedesktop/NetworkManager/Settings/9 /".to_owned(),
            "Register nap sysdeck-bt".to_owned(),
        ]
    );
    assert!(network.sharing().await, "the bridge is up");
}

#[tokio::test]
async fn the_profile_of_the_bridge_is_used_again_and_not_made_twice() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), true).await;
    let connection = fake.bus.connect().await;
    Network::new(&connection)
        .start_sharing(ADAPTER)
        .await
        .unwrap();
    let log = fake.log();
    assert!(
        !log.iter().any(|line| line.starts_with("AddConnection")),
        "{log:?}"
    );
    assert!(log.contains(&"Activate /org/freedesktop/NetworkManager/Settings/5 /".to_owned()));
}

#[tokio::test]
async fn stopping_tells_bluez_to_forget_the_bridge_and_takes_it_down() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), true).await;
    let connection = fake.bus.connect().await;
    let network = Network::new(&connection);
    network.start_sharing(ADAPTER).await.unwrap();
    network.stop_sharing(ADAPTER).await.unwrap();
    let log = fake.log();
    assert_eq!(&log[log.len() - 2..], ["Unregister nap", "Disconnect 13"]);
    assert!(!network.sharing().await);
}

#[tokio::test]
async fn stopping_when_nothing_is_shared_is_not_an_error() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let connection = fake.bus.connect().await;
    Network::new(&connection)
        .stop_sharing(ADAPTER)
        .await
        .unwrap();
}

#[tokio::test]
async fn without_networkmanager_sharing_says_why_and_nothing_is_reported_as_shared() {
    let fake = Fake::start(None).await;
    let connection = fake.bus.connect().await;
    let network = Network::new(&connection);
    assert!(!network.sharing().await);
    assert!(network.start_sharing(ADAPTER).await.is_err());
}

#[tokio::test]
async fn a_phone_network_is_joined_with_a_new_profile_on_its_device() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let connection = fake.bus.connect().await;
    Network::new(&connection)
        .use_network(PHONE_ADDRESS, NAME, true)
        .await
        .unwrap();
    assert_eq!(
        fake.log(),
        [
            "AddConnection bluetooth Phone (Bluetooth network) auto".to_owned(),
            format!("Activate /org/freedesktop/NetworkManager/Settings/9 {PHONE_DEVICE}"),
        ]
    );
}

#[tokio::test]
async fn the_address_is_found_whatever_the_case() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let connection = fake.bus.connect().await;
    let lower = PHONE_ADDRESS.to_lowercase();
    Network::new(&connection)
        .use_network(&lower, NAME, true)
        .await
        .unwrap();
}

#[tokio::test]
async fn leaving_a_phone_network_disconnects_its_device() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let connection = fake.bus.connect().await;
    Network::new(&connection)
        .use_network(PHONE_ADDRESS, NAME, false)
        .await
        .unwrap();
    assert_eq!(fake.log(), ["Disconnect 5"]);
}

#[tokio::test]
async fn a_device_networkmanager_does_not_know_or_a_bad_address_is_refused() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let connection = fake.bus.connect().await;
    let network = Network::new(&connection);
    let unknown = network.use_network("AA:BB:CC:DD:EE:99", NAME, true).await;
    assert!(unknown.unwrap_err().contains("no Bluetooth device"));
    for bad in [
        "",
        "AA:BB",
        "not an address",
        "AA:BB:CC:DD:EE:FF:00",
        "GG:BB:CC:DD:EE:FF",
    ] {
        let result = network.use_network(bad, NAME, true).await;
        assert!(
            result.unwrap_err().contains("not a Bluetooth address"),
            "{bad:?}"
        );
    }
    assert!(fake.log().is_empty());
}

#[test]
fn an_address_is_six_pairs_of_hexadecimal_digits() {
    use tether::parse_address;
    assert_eq!(
        parse_address("aa:BB:0c:00:ff:10"),
        Some([0xaa, 0xbb, 0x0c, 0x00, 0xff, 0x10])
    );
    for bad in [
        "",
        "AA:BB:CC:DD:EE",
        "AA:BB:CC:DD:EE:FF:00",
        "A:BB:CC:DD:EE:FF",
        "AAA:BB:CC:DD:EE:F",
        "AA-BB-CC-DD-EE-FF",
        "+A:BB:CC:DD:EE:FF",
    ] {
        assert_eq!(parse_address(bad), None, "{bad:?}");
    }
}

#[test]
fn only_paths_under_networkmanager_are_ever_called() {
    assert!(Network::object(BRIDGE_DEVICE).is_ok());
    assert!(Network::object("/org/bluez/hci0").is_err());
    assert!(Network::object("/org/freedesktop/NetworkManagerX/Devices/1").is_err());
    assert!(Network::object("nope").is_err());
}

#[test]
fn the_bridge_shares_the_connection_and_only_goes_up_when_asked() {
    let profile = share::bridge_profile();
    let text = |section: &str, key: &str| -> String {
        let value: &str = (&profile[section][key]).try_into().unwrap();
        value.to_owned()
    };
    assert_eq!(text("connection", "type"), "bridge");
    assert_eq!(text("connection", "interface-name"), BRIDGE);
    assert_eq!(text("ipv4", "method"), "shared");
    assert_eq!(text("ipv6", "method"), "ignore");
    let autoconnect: bool = (&profile["connection"]["autoconnect"]).try_into().unwrap();
    assert!(!autoconnect);
}

#[test]
fn the_profile_of_a_phone_has_its_address_and_a_name_cleaned_of_control_characters() {
    let profile = tether::tether_profile(&[1, 2, 3, 4, 5, 6], "Ph\x1bone\n");
    let id: &str = (&profile["connection"]["id"]).try_into().unwrap();
    assert_eq!(id, "Ph?one? (Bluetooth network)");
    let kind: &str = (&profile["bluetooth"]["type"]).try_into().unwrap();
    assert_eq!(kind, "panu");
    let long = tether::tether_profile(&[0; 6], &"x".repeat(200));
    let id: &str = (&long["connection"]["id"]).try_into().unwrap();
    assert!(id.len() < 100);
}
