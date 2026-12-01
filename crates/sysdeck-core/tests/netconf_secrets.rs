//! Saving a profile whose password NetworkManager keeps apart.

mod netconf_fake;

use netconf_fake::{LOCKED, PROFILE, Stored, WIFI, fixture, manual};
use sysdeck_core::netconf::{ClientError, save};

fn secret(stored: &Stored) -> Option<String> {
    let stored = stored.lock().unwrap();
    let psk = stored.get("802-11-wireless-security")?.get("psk")?;
    psk.downcast_ref::<&str>().ok().map(str::to_owned)
}

#[tokio::test]
async fn saving_a_wifi_profile_keeps_its_password() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    assert_eq!(
        secret(&fixture.wifi),
        None,
        "the settings carry no password"
    );
    save(&connection, WIFI, &manual()).await.unwrap();
    assert_eq!(secret(&fixture.wifi).as_deref(), Some("hunter2hunter2"));
    let stored = fixture.wifi.lock().unwrap();
    assert!(stored["802-11-wireless-security"].contains_key("key-mgmt"));
    assert!(stored["ipv4"].contains_key("address-data"));
}

#[tokio::test]
async fn a_profile_whose_password_cannot_be_read_is_not_saved() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    let result = save(&connection, LOCKED, &manual()).await;
    assert!(matches!(result, Err(ClientError::Bus(_))), "{result:?}");
    assert!(!fixture.locked.lock().unwrap()["ipv4"].contains_key("address-data"));
}

#[tokio::test]
async fn a_profile_without_a_security_section_does_not_ask_for_secrets() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    save(&connection, PROFILE, &manual()).await.unwrap();
    assert!(
        !fixture
            .stored
            .lock()
            .unwrap()
            .contains_key("802-11-wireless-security")
    );
}

#[tokio::test]
async fn both_families_are_saved_in_the_same_update() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    save(&connection, PROFILE, &manual()).await.unwrap();
    let stored = fixture.stored.lock().unwrap();
    assert!(stored.contains_key("ipv4") && stored.contains_key("ipv6"));
}

#[tokio::test]
async fn saving_a_vpn_profile_keeps_its_secrets() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    assert!(!fixture.vpn.lock().unwrap()["vpn"].contains_key("secrets"));
    save(&connection, netconf_fake::VPN, &manual())
        .await
        .unwrap();
    let stored = fixture.vpn.lock().unwrap();
    let secrets: &str = stored["vpn"]["secrets"].downcast_ref().unwrap();
    assert_eq!(secrets, "password=hunter2");
    assert!(
        stored["vpn"].contains_key("service-type"),
        "the rest of the section stays"
    );
}
