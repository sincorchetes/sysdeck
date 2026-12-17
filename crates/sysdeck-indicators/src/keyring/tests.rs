use std::{path::PathBuf, sync::Arc, time::Duration};

use sysdeck_keyringd::{
    owners::Everyone,
    service::{NAME, PATH, Service},
    shared::Shared,
    state::State as VaultState,
};
use sysdeck_testutil::PrivateBus;
use sysdeck_vault::crypto::Params;
use zbus::Proxy;

use super::*;
use crate::icon::{Tone, glyph};
use sysdeck_core::bar_indicators::Indicator;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const PASSWORD: &str = "correct horse";

#[test]
fn no_vault_is_no_icon_and_a_vault_is_a_lock_or_a_key() {
    assert_eq!(state_of(false, None), None);
    assert_eq!(state_of(true, None), Some(State::Keyring(Keyring::Locked)));
    assert_eq!(state_of(true, Some((false, false))), None);
    assert_eq!(
        state_of(false, Some((true, false))),
        Some(State::Keyring(Keyring::Locked))
    );
    assert_eq!(
        state_of(false, Some((true, true))),
        Some(State::Keyring(Keyring::Unlocked))
    );
}

#[test]
fn the_lock_is_muted_and_the_key_is_the_accent_of_the_profile() {
    let icon = |keyring| State::Keyring(keyring).icon();
    assert_eq!(
        (icon(Keyring::Locked).glyph, icon(Keyring::Locked).tone),
        (glyph::LOCK, Tone::Muted)
    );
    assert_eq!(
        (icon(Keyring::Unlocked).glyph, icon(Keyring::Unlocked).tone),
        (glyph::KEY, Tone::Accent)
    );
    assert_eq!((glyph::LOCK, glyph::KEY), ('\u{f023}', '\u{f084}'));
    assert_eq!(
        State::Keyring(Keyring::Locked).indicator(),
        Indicator::Keyring
    );
}

struct Rig {
    bus: PrivateBus,
    _server: zbus::Connection,
    folder: PathBuf,
    shared: Arc<Shared>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn rig(label: &str, vault: bool) -> Rig {
    let bus = PrivateBus::start();
    let folder = std::env::temp_dir().join(format!("sysdeck-ind-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let state = VaultState::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    if vault {
        shared
            .with(|state, now| state.create(PASSWORD.as_bytes(), now))
            .unwrap();
    }
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Service::new(shared.clone(), Arc::new(Everyone)))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    Rig {
        bus,
        _server: server,
        folder,
        shared,
    }
}
async fn read(rig: &Rig, has_vault: bool) -> Option<State> {
    read_on(&rig.bus.connect().await, has_vault).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_is_not_there_shows_the_lock_if_a_vault_is_on_the_disk() {
    let bus = PrivateBus::start();
    let connection = bus.connect().await;
    assert_eq!(
        read_on(&connection, true).await,
        Some(State::Keyring(Keyring::Locked))
    );
    assert_eq!(read_on(&connection, false).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_is_there_says_whether_it_is_open_whatever_the_disk_says() {
    let rig = rig("read", true).await;
    assert_eq!(
        read(&rig, false).await,
        Some(State::Keyring(Keyring::Unlocked))
    );
    rig.shared.lock();
    assert_eq!(
        read(&rig, false).await,
        Some(State::Keyring(Keyring::Locked))
    );
    let none = self::rig("read-none", false).await;
    assert_eq!(read(&none, true).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn locking_and_unlocking_are_told() {
    let rig = rig("follow", true).await;
    let connection = rig.bus.connect().await;
    let (events, mut told) = mpsc::channel(1);
    let follower = tokio::spawn(async move { follow_on(&connection, &events).await });
    let client = Proxy::new(&rig.bus.connect().await, NAME, PATH, NAME)
        .await
        .unwrap();
    let mut heard = false;
    for _ in 0..40 {
        rig.shared
            .with(|state, now| state.unlock(PASSWORD.as_bytes(), now))
            .ok();
        client.call::<_, _, ()>("Lock", &()).await.unwrap();
        if tokio::time::timeout(Duration::from_millis(250), told.recv())
            .await
            .is_ok_and(|told| told.is_some())
        {
            heard = true;
            break;
        }
    }
    follower.abort();
    assert!(heard, "a lock was not told");
}

#[test]
fn a_vault_is_the_file_in_its_folder_and_nothing_else_is() {
    let folder = std::env::temp_dir().join(format!("sysdeck-ind-vault-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    assert!(!vault_in(Some(folder.clone())));
    assert!(!vault_in(None));
    std::fs::write(folder.join("other"), b"x").unwrap();
    assert!(!vault_in(Some(folder.clone())));
    std::fs::create_dir(folder.join(VAULT_FILE)).unwrap();
    assert!(!vault_in(Some(folder.clone())), "a folder is not the file");
    std::fs::remove_dir(folder.join(VAULT_FILE)).unwrap();
    std::fs::write(folder.join(VAULT_FILE), b"x").unwrap();
    assert!(vault_in(Some(folder.clone())));
    let _ = std::fs::remove_dir_all(&folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_name_coming_to_the_bus_is_not_told() {
    let rig = rig("follow-other", true).await;
    let connection = rig.bus.connect().await;
    let (events, mut told) = mpsc::channel(1);
    let follower = tokio::spawn(async move { follow_on(&connection, &events).await });
    let client = Proxy::new(&rig.bus.connect().await, NAME, PATH, NAME)
        .await
        .unwrap();
    // The following is on when a lock is told.
    for _ in 0..40 {
        rig.shared
            .with(|state, now| state.unlock(PASSWORD.as_bytes(), now))
            .ok();
        client.call::<_, _, ()>("Lock", &()).await.unwrap();
        if tokio::time::timeout(Duration::from_millis(250), told.recv())
            .await
            .is_ok_and(|told| told.is_some())
        {
            break;
        }
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    while told.try_recv().is_ok() {}
    let other = rig.bus.connect().await;
    other.request_name("org.example.Other").await.unwrap();
    let told = tokio::time::timeout(Duration::from_millis(600), told.recv()).await;
    follower.abort();
    assert!(told.is_err(), "the name of another program was told");
}
