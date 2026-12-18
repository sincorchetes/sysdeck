//! The hotspot and the connectivity check, on their own and against the fake NetworkManager.

use super::{hotspot::hotspot_profile, security::Section, *};
use crate::{
    fake::{Fake, WLAN},
    model::{HOTSPOT_ID, HotspotBand},
};

fn password() -> Secret {
    Secret::for_security(Security::Wpa2, "hunter2hunter2").unwrap()
}

fn text<'a>(section: &'a Section, key: &str) -> &'a str {
    (&section[key]).try_into().unwrap()
}

fn start(security: Security, name: &str, band: HotspotBand) -> Command {
    Command::StartHotspot {
        interface: WLAN.into(),
        name: name.into(),
        security,
        password: password(),
        band,
    }
}

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[test]
fn a_hotspot_is_an_access_point_that_shares_the_connection_and_never_starts_by_itself() {
    let profile = hotspot_profile("lab", Security::Wpa2, &password(), HotspotBand::Ghz24).unwrap();
    assert_eq!(text(&profile["connection"], "id"), HOTSPOT_ID);
    let auto: bool = (&profile["connection"]["autoconnect"]).try_into().unwrap();
    assert!(!auto);
    assert_eq!(text(&profile["802-11-wireless"], "mode"), "ap");
    assert_eq!(text(&profile["802-11-wireless"], "band"), "bg");
    assert_eq!(text(&profile["ipv4"], "method"), "shared");
    let secured = &profile["802-11-wireless-security"];
    assert_eq!(text(secured, "key-mgmt"), "wpa-psk");
    assert_eq!(text(secured, "psk"), "hunter2hunter2");
}

#[test]
fn the_band_and_the_security_follow_what_was_chosen_and_there_is_no_open_hotspot() {
    let five = hotspot_profile("lab", Security::Wpa3, &password(), HotspotBand::Ghz5).unwrap();
    assert_eq!(text(&five["802-11-wireless"], "band"), "a");
    assert_eq!(text(&five["802-11-wireless-security"], "key-mgmt"), "sae");
    for open in [
        Security::Open,
        Security::Owe,
        Security::Wep,
        Security::Enterprise,
    ] {
        assert!(hotspot_profile("lab", open, &password(), HotspotBand::Ghz24).is_err());
    }
}

#[test]
fn a_name_that_is_empty_too_long_or_has_control_characters_is_refused() {
    for name in ["", &"n".repeat(33), "a\u{1b}b"] {
        assert!(hotspot_profile(name, Security::Wpa2, &password(), HotspotBand::Ghz24).is_err());
    }
    assert!(
        hotspot_profile(
            &"n".repeat(32),
            Security::Wpa2,
            &password(),
            HotspotBand::Ghz24
        )
        .is_ok()
    );
}

#[tokio::test]
async fn starting_one_saves_its_profile_and_brings_it_up_with_no_access_point() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert_eq!(
        nm.run(&start(Security::Wpa2, "lab", HotspotBand::Ghz24))
            .await,
        Ok(Reply::Done)
    );
    let log = fake.log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with("Add lab wpa-psk hunter2hunter2"),
        "{log:?}"
    );
    assert!(log[0].ends_with(&format!("{WLAN} /")), "{log:?}");
}

#[tokio::test]
async fn starting_one_takes_the_saved_profile_of_the_old_hotspot_away_first() {
    let fake = Fake::sharing().await;
    let nm = client(&fake).await;
    let started = nm
        .run(&start(Security::Wpa2, "lab", HotspotBand::Ghz24))
        .await;
    assert_eq!(started, Ok(Reply::Done));
    let log = fake.log();
    assert_eq!(log.len(), 2, "{log:?}");
    assert_eq!(log[0], format!("Delete {HOTSPOT_ID}"));
    assert!(log[1].starts_with("Add lab"), "{log:?}");
}

#[tokio::test]
async fn a_profile_that_is_not_the_hotspot_is_never_taken_away_with_it() {
    let fake = Fake::sharing().await;
    let nm = client(&fake).await;
    let _ = nm
        .run(&start(Security::Wpa2, "lab", HotspotBand::Ghz24))
        .await;
    // The profile of `home` is the other one the fake has, and it is still there to be listed.
    let networks = nm.snapshot().await.unwrap().networks;
    assert_eq!(networks[0].saved.as_deref(), Some(crate::fake::PROFILE));
    assert!(!fake.log().contains(&"Delete".to_owned()));
}

#[tokio::test]
async fn a_hotspot_that_cannot_be_made_sends_nothing() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert!(
        nm.run(&start(Security::Open, "lab", HotspotBand::Ghz24))
            .await
            .is_err()
    );
    assert!(
        nm.run(&start(Security::Wpa2, "", HotspotBand::Ghz24))
            .await
            .is_err()
    );
    let outside = Command::StartHotspot {
        interface: "/org/bluez/hci0".into(),
        name: "lab".into(),
        security: Security::Wpa2,
        password: password(),
        band: HotspotBand::Ghz24,
    };
    assert!(nm.run(&outside).await.is_err());
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn the_snapshot_says_whether_the_hotspot_is_up_and_how_connected_the_machine_is() {
    let idle = client(&Fake::start().await).await.snapshot().await.unwrap();
    assert!(!idle.hotspot);
    assert_eq!(idle.connectivity, crate::model::Connectivity::Limited);
    let sharing = client(&Fake::sharing().await)
        .await
        .snapshot()
        .await
        .unwrap();
    assert!(sharing.hotspot);
}

#[tokio::test]
async fn asking_for_a_check_reaches_networkmanager() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert_eq!(nm.run(&Command::CheckConnectivity).await, Ok(Reply::Done));
    assert_eq!(fake.log(), ["CheckConnectivity"]);
}
