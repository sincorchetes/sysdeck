//! Reading and saving a profile against a NetworkManager on a private bus.

mod netconf_fake;

use netconf_fake::{LOGIN, PROFILE, fixture, manual};
use sysdeck_core::netconf::{
    ClientError, ConfigError, EditError, IpConfig, Ipv4Settings, Method, read, save,
};
use sysdeck_testutil::PrivateBus;

#[tokio::test]
async fn a_profile_is_read() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    assert_eq!(read(&connection, PROFILE).await, Ok(IpConfig::default()));
}

#[tokio::test]
async fn saved_settings_are_what_the_profile_reads_back_and_the_rest_stays() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    save(&connection, PROFILE, &manual()).await.unwrap();
    assert_eq!(read(&connection, PROFILE).await, Ok(manual()));
    let stored = fixture.stored.lock().unwrap();
    assert!(stored.contains_key("connection"), "the other sections stay");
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
async fn settings_that_are_not_valid_are_refused_before_anything_is_sent() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    let bad = IpConfig {
        v4: Ipv4Settings {
            method: Method::Manual,
            ..Ipv4Settings::default()
        },
        ..IpConfig::default()
    };
    let result = save(&connection, PROFILE, &bad).await;
    assert_eq!(
        result,
        Err(ClientError::Edit(EditError::Invalid(
            ConfigError::NoAddress
        )))
    );
    let stored = fixture.stored.lock().unwrap();
    assert_eq!(stored["ipv4"].len(), 1, "nothing was written");
}

#[tokio::test]
async fn a_profile_that_logs_in_is_saved_with_its_password_and_its_login() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    save(&connection, LOGIN, &manual()).await.unwrap();
    let stored = fixture.login.lock().unwrap();
    assert!(
        stored["ipv4"].contains_key("address-data"),
        "the addresses were written"
    );
    let login = &stored["802-1x"];
    assert!(login.contains_key("identity"), "the login stays");
    let password: &str = login["password"].downcast_ref().unwrap();
    assert_eq!(password, "hunter2", "its password is sent again, not lost");
}

#[tokio::test]
async fn a_path_outside_the_saved_profiles_is_never_called() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    for path in [
        "/org/bluez/hci0",
        "/org/freedesktop/NetworkManager/Devices/1",
        "nope",
    ] {
        assert!(
            matches!(read(&connection, path).await, Err(ClientError::Bus(_))),
            "{path}"
        );
        assert!(matches!(
            save(&connection, path, &manual()).await,
            Err(ClientError::Bus(_))
        ));
    }
}

#[tokio::test]
async fn without_networkmanager_the_error_says_why() {
    let bus = PrivateBus::start();
    let connection = bus.connect().await;
    assert!(matches!(
        read(&connection, PROFILE).await,
        Err(ClientError::Bus(_))
    ));
}
