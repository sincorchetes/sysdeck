//! Making, reading, changing and deleting profiles, against the fake NetworkManager.

use sysdeck_core::gsm_profile::GsmProfile;

use super::*;
use crate::fake::{Fake, GSM_PROFILE, OTHER_PROFILE, uuid_of};

fn profile() -> GsmProfile {
    GsmProfile {
        name: "Vodafone".into(),
        apn: "airtelwap.es".into(),
        username: "wap".into(),
        password: Some("wap".into()),
        pin: Some("4321".into()),
        home_only: false,
        number: String::new(),
    }
}

async fn run(fake: &Fake, command: Command) -> Result<Reply, String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
}

#[tokio::test]
async fn a_new_profile_is_saved_with_its_password_and_pin() {
    let fake = Fake::start().await;
    let create = Command::Create {
        profile: Box::new(profile()),
    };
    assert_eq!(run(&fake, create).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        ["AddConnection gsm Vodafone apn=airtelwap.es password=wap pin=4321"]
    );
}

#[tokio::test]
async fn editing_without_a_new_password_or_pin_keeps_the_ones_the_profile_has() {
    let fake = Fake::start().await;
    let edit = GsmProfile {
        name: "Orange 2".into(),
        apn: "internet".into(),
        password: None,
        pin: None,
        ..profile()
    };
    let save = Command::Save {
        path: GSM_PROFILE.into(),
        profile: Box::new(edit),
    };
    assert_eq!(run(&fake, save).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        ["Update Orange 2 apn=internet password=oldpass pin=1234"],
        "the secrets it had went again with it"
    );
}

#[tokio::test]
async fn editing_with_a_new_password_replaces_it() {
    let fake = Fake::start().await;
    let edit = GsmProfile {
        pin: None,
        ..profile()
    };
    let save = Command::Save {
        path: GSM_PROFILE.into(),
        profile: Box::new(edit),
    };
    run(&fake, save).await.unwrap();
    assert_eq!(
        fake.log(),
        ["Update Vodafone apn=airtelwap.es password=wap pin=1234"]
    );
}

#[tokio::test]
async fn a_profile_is_read_for_editing_without_its_secrets() {
    let fake = Fake::start().await;
    let reply = run(
        &fake,
        Command::Load {
            path: GSM_PROFILE.into(),
        },
    )
    .await
    .unwrap();
    let Reply::Loaded(found) = reply else {
        panic!("expected the profile");
    };
    assert_eq!(
        (found.name.as_str(), found.apn.as_str()),
        ("Orange", "orange.es")
    );
    assert_eq!((found.password, found.pin), (None, None));
}

#[tokio::test]
async fn deleting_a_profile_deletes_it() {
    let fake = Fake::start().await;
    assert_eq!(
        run(
            &fake,
            Command::Delete {
                path: GSM_PROFILE.into(),
                uuid: uuid_of("Orange"),
            }
        )
        .await,
        Ok(Reply::Done)
    );
    assert_eq!(fake.log(), ["Delete Orange"]);
}

#[tokio::test]
async fn a_path_now_held_by_another_profile_deletes_nothing_and_says_so() {
    let fake = Fake::start().await;
    let command = Command::Delete {
        path: GSM_PROFILE.into(),
        uuid: uuid_of("Somebody else"),
    };
    let error = run(&fake, command).await.unwrap_err();
    assert_eq!(error, rust_i18n::t!("profile_changed"));
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn what_does_not_pass_the_checks_or_is_not_a_mobile_profile_is_never_saved() {
    let fake = Fake::start().await;
    let bad = |change: fn(&mut GsmProfile)| {
        let mut p = profile();
        change(&mut p);
        Command::Create {
            profile: Box::new(p),
        }
    };
    for command in [
        bad(|p| p.name.clear()),
        bad(|p| p.apn = "bad apn".into()),
        bad(|p| p.pin = Some("12".into())),
        bad(|p| p.number = "no".into()),
        Command::Save {
            path: OTHER_PROFILE.into(),
            profile: Box::new(profile()),
        },
        Command::Load {
            path: OTHER_PROFILE.into(),
        },
        Command::Load {
            path: "/org/bluez/hci0".into(),
        },
        Command::Save {
            path: "/org/bluez/hci0".into(),
            profile: Box::new(profile()),
        },
        Command::Delete {
            path: "/org/bluez/hci0".into(),
            uuid: uuid_of("Orange"),
        },
    ] {
        assert!(run(&fake, command).await.is_err());
    }
    assert!(fake.log().is_empty());
}
