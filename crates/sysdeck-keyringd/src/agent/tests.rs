//! The agent as NetworkManager meets it: its methods called over a bus, with a prompter that
//! answers as the user would.

use std::{collections::HashMap, fs, path::PathBuf};

use sysdeck_testutil::PrivateBus;
use sysdeck_vault::{Kind, crypto::Params};
use zbus::{ObjectPath, OwnedVariant, Proxy, Variant};

use super::*;
use crate::{prompt::tests::Script, state::State};

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
pub(super) const PASSWORD: &str = "correct horse";
const UUID: &str = "0f7c4d2e-1111-4222-8333-444455556666";
const OTHER: &str = "aaaaaaaa-1111-4222-8333-444455556666";
const WIFI: &str = "802-11-wireless-security";
const NAME: &str = "org.sysdeck.test.agent";

pub(super) struct Rig {
    pub(super) _bus: PrivateBus,
    pub(super) _server: Connection,
    pub(super) folder: PathBuf,
    pub(super) shared: Arc<Shared>,
    pub(super) script: Arc<Script>,
    pub(super) client: Proxy<'static>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// An agent over a keyring that is `made` (a vault is there) and `open`, asking `script`.
pub(super) async fn rig(label: &str, made: bool, open: bool, script: Script) -> Rig {
    let bus = PrivateBus::start();
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-keyringd-agent-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    if made {
        shared
            .with(|state, now| state.create(PASSWORD.as_bytes(), now))
            .unwrap();
        if !open {
            shared.lock();
        }
    }
    let script = Arc::new(script);
    let server = bus.connect().await;
    let agent = Agent::new(shared.clone(), script.clone(), bus.connect().await);
    serve(&server, agent).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let client = Proxy::new(
        &networkmanager_on(&bus).await,
        NAME,
        PATH,
        "org.freedesktop.NetworkManager.SecretAgent",
    )
    .await
    .unwrap();
    Rig {
        _bus: bus,
        _server: server,
        folder,
        shared,
        script,
        client,
    }
}

/// A connection that holds the name of NetworkManager: the only caller the agent answers.
pub(super) async fn networkmanager_on(bus: &PrivateBus) -> Connection {
    let networkmanager = bus.connect().await;
    networkmanager.request_name(NETWORKMANAGER).await.unwrap();
    networkmanager
}

pub(super) fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().unwrap()
}

pub(super) fn section(pairs: Vec<(&str, OwnedVariant)>) -> HashMap<String, OwnedVariant> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

pub(super) fn wifi(uuid: &str, psk: Option<&str>) -> Settings {
    let mut security = vec![("key-mgmt", owned("wpa-psk"))];
    if let Some(psk) = psk {
        security.push(("psk", owned(psk)));
    }
    HashMap::from([
        (
            "connection".to_owned(),
            section(vec![("uuid", owned(uuid)), ("id", owned("home"))]),
        ),
        (WIFI.to_owned(), section(security)),
    ])
}

pub(super) fn path() -> ObjectPath<'static> {
    ObjectPath::try_from("/org/freedesktop/NetworkManager/Settings/1").unwrap()
}

pub(super) async fn get(
    rig: &Rig,
    connection: Settings,
    setting: &str,
    flags: u32,
) -> zbus::Result<Settings> {
    rig.client
        .call(
            "GetSecrets",
            &(connection, path(), setting, Vec::<String>::new(), flags),
        )
        .await
}

pub(super) async fn save(rig: &Rig, connection: Settings) {
    rig.client
        .call::<_, _, ()>("SaveSecrets", &(connection, path()))
        .await
        .unwrap();
}

pub(super) fn psk_of(answer: &Settings) -> String {
    answer[WIFI]["psk"]
        .downcast_ref::<&str>()
        .unwrap()
        .to_owned()
}

pub(super) fn error_of(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, ..) => name.to_string(),
        other => format!("{other:?}"),
    }
}

pub(super) fn names(rig: &Rig) -> Vec<String> {
    let items = rig.shared.with(|state, _| state.list()).unwrap();
    items.into_iter().map(|item| item.name).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_networkmanager_hands_over_is_kept_and_given_back() {
    let rig = rig("roundtrip", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, Some("correct horse battery"))).await;
    let answer = get(&rig, wifi(UUID, None), WIFI, 0).await.unwrap();
    assert_eq!(psk_of(&answer), "correct horse battery");
    assert!(rig.script.asked().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_kept_is_an_entry_of_the_network_kind_found_by_uuid_and_setting() {
    let rig = rig("shape", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, Some("secret"))).await;
    let items = rig.shared.with(|state, _| state.list()).unwrap();
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.kind, Kind::Network);
    assert_eq!(item.name, "home (802-11-wireless-security)");
    assert_eq!(item.attributes["uuid"], UUID);
    assert_eq!(item.attributes["setting"], WIFI);
    assert_eq!(item.attributes["connection"], "home");
    // The list never says the secret.
    assert!(!format!("{items:?}").contains("secret"));
}

#[tokio::test(flavor = "multi_thread")]
async fn keeping_it_again_replaces_it_and_does_not_add_another() {
    let rig = rig("replace", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, Some("old"))).await;
    save(&rig, wifi(UUID, Some("new"))).await;
    assert_eq!(names(&rig).len(), 1);
    let answer = get(&rig, wifi(UUID, None), WIFI, 0).await.unwrap();
    assert_eq!(psk_of(&answer), "new");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_kept_is_no_secrets_so_that_the_next_agent_is_asked() {
    let rig = rig("none", true, true, Script::typing(&[])).await;
    let error = get(&rig, wifi(UUID, None), WIFI, 0).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"), "{error:?}");
    save(&rig, wifi(UUID, Some("x"))).await;
    let error = get(&rig, wifi(OTHER, None), WIFI, 0).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_wrong_is_not_given_again() {
    let rig = rig("new", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, Some("wrong"))).await;
    let error = get(&rig, wifi(UUID, None), WIFI, 0x2).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_is_not_one_and_a_setting_that_is_not_kept_here_get_nothing() {
    let rig = rig("bad", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, Some("x"))).await;
    let error = get(&rig, wifi("../x", None), WIFI, 0).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"), "{error:?}");
    let error = get(&rig, wifi(UUID, None), "ipv4", 0).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_secrets_of_a_vpn_are_kept_together_and_given_in_its_own_shape() {
    let rig = rig("vpn", true, true, Script::typing(&[])).await;
    let secrets = HashMap::from([
        ("password".to_owned(), "p".to_owned()),
        ("otp".to_owned(), "123456".to_owned()),
    ]);
    let mut vpn = HashMap::from([(
        "connection".to_owned(),
        section(vec![("uuid", owned(UUID)), ("id", owned("work"))]),
    )]);
    vpn.insert("vpn".to_owned(), section(vec![("secrets", owned(secrets))]));
    save(&rig, vpn.clone()).await;
    let answer = get(&rig, vpn, "vpn", 0).await.unwrap();
    let held: HashMap<String, String> = answer["vpn"]["secrets"]
        .try_clone()
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(held["password"], "p");
    assert_eq!(held["otp"], "123456");
}

#[tokio::test(flavor = "multi_thread")]
async fn forgetting_a_connection_forgets_all_its_secrets_and_only_its_own() {
    let rig = rig("forget", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, Some("a"))).await;
    save(&rig, wifi(OTHER, Some("b"))).await;
    rig.client
        .call::<_, _, ()>("DeleteSecrets", &(wifi(UUID, None), path()))
        .await
        .unwrap();
    let error = get(&rig, wifi(UUID, None), WIFI, 0).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"));
    let kept = get(&rig, wifi(OTHER, None), WIFI, 0).await.unwrap();
    assert_eq!(psk_of(&kept), "b");
}
