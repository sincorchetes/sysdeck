//! The Secret Service over a private bus, with a client that speaks the specification, a user who
//! is scripted, and programs that are told apart by name.

use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use futures_util::future::BoxFuture;
use sysdeck_core::keyring::prompt::{Action, Kind, Verdict};
use sysdeck_testutil::PrivateBus;
use sysdeck_vault::crypto::Params;
use zbus::{Connection, OwnedObjectPath, OwnedVariant as OwnedValue, Proxy, Variant as Value};
use zeroize::Zeroizing;

use super::*;
use crate::{
    peer::{Peers, Program, Unknown},
    prompt::Unreachable,
    state::State,
};

mod claim;
mod flow;
mod gate;
mod limits;
mod order;
mod trace;
mod unlock;
mod unsaved;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
pub(super) const PASSWORD: &str = "correct horse";
pub(super) const SESSION: &str = "org.freedesktop.Secret.Session";
pub(super) const SERVICE: &str = "org.freedesktop.Secret.Service";
pub(super) const COLLECTION: &str = "org.freedesktop.Secret.Collection";
pub(super) const ITEM: &str = "org.freedesktop.Secret.Item";

/// Which program each connection is: by the name the bus gave it.
#[derive(Default)]
pub(super) struct Programs(Mutex<HashMap<String, Program>>);

impl Programs {
    pub(super) fn set(&self, connection: &Connection, exe: &str, hash: &str) {
        let name = connection.unique_name().unwrap().to_string();
        let program = Program {
            exe: exe.to_owned(),
            hash: hash.to_owned(),
        };
        self.0.lock().unwrap().insert(name, program);
    }
}

impl Peers for Programs {
    fn identify(&self, sender: &str) -> BoxFuture<'_, Result<Program, Unknown>> {
        let found = self.0.lock().unwrap().get(sender).cloned();
        Box::pin(async move { found.ok_or(Unknown::Gone) })
    }
}

/// What the user does: the passwords typed, and the answers to "may this program?".
pub(super) struct User {
    pub(super) passwords: Mutex<VecDeque<Option<&'static str>>>,
    pub(super) answers: Mutex<VecDeque<Option<Verdict>>>,
    pub(super) asked: Mutex<Vec<(String, Action)>>,
}

impl crate::prompt::Prompter for User {
    fn ask(
        &self,
        _: Kind,
        _: Option<u32>,
        _: bool,
    ) -> BoxFuture<'_, Result<Option<Zeroizing<String>>, Unreachable>> {
        Box::pin(async move {
            match self.passwords.lock().unwrap().pop_front() {
                Some(typed) => Ok(typed.map(|text| Zeroizing::new(text.to_owned()))),
                None => Err(Unreachable),
            }
        })
    }

    fn allow(
        &self,
        program: &str,
        action: Action,
    ) -> BoxFuture<'_, Result<Option<Verdict>, Unreachable>> {
        let program = program.to_owned();
        Box::pin(async move {
            self.asked.lock().unwrap().push((program, action));
            match self.answers.lock().unwrap().pop_front() {
                Some(answer) => Ok(answer),
                None => Err(Unreachable),
            }
        })
    }
}

pub(super) struct Rig {
    pub(super) bus: PrivateBus,
    pub(super) server: Connection,
    pub(super) client: Connection,
    pub(super) shared: Arc<Shared>,
    pub(super) ctx: Arc<Context>,
    pub(super) user: Arc<User>,
    pub(super) programs: Arc<Programs>,
    pub(super) folder: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// The service on a bus of its own, over a keyring that exists, is `open` or locked, and has a
/// user who answers `answers` to "may this program?". The client is the program
/// `/usr/bin/secret-tool`.
pub(super) async fn rig(label: &str, open: bool, answers: Vec<Option<Verdict>>) -> Rig {
    let folder = std::env::temp_dir().join(format!("sysdeck-ss-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    shared
        .with(|state, now| state.create(PASSWORD.as_bytes(), now))
        .unwrap();
    if !open {
        shared.lock();
    }
    let user = Arc::new(User {
        passwords: Mutex::new([Some(PASSWORD)].into()),
        answers: Mutex::new(answers.into()),
        asked: Mutex::default(),
    });
    let programs = Arc::new(Programs::default());
    trace::begin();
    trace::step("the bus starts");
    let bus = PrivateBus::start();
    trace::step("the server connects");
    let server = bus.connect().await;
    trace::step("the service is served");
    let claimed = serve_with_context(&server, shared.clone(), user.clone(), programs.clone()).await;
    let (claim, ctx) = claimed.unwrap();
    assert_eq!(claim, Claim::Served);
    trace::step("the client connects");
    let client = bus.connect().await;
    programs.set(&client, "/usr/bin/secret-tool", "aa");
    trace::step("the rig is ready");
    Rig {
        ctx,
        bus,
        server,
        client,
        shared,
        user,
        programs,
        folder,
    }
}

impl Rig {
    pub(super) async fn proxy(
        &self,
        client: &Connection,
        path: &str,
        interface: &str,
    ) -> Proxy<'static> {
        // No cache: a property that changed with no signal is read as it is now.
        zbus::proxy::Builder::<Proxy>::new(client)
            .destination(NAME)
            .path(path.to_owned())
            .interface(interface.to_owned())
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .unwrap()
    }

    /// `OpenSession("plain")`, as libsecret does it.
    pub(super) async fn open_session(&self, client: &Connection) -> OwnedObjectPath {
        let service = self.proxy(client, SERVICE_PATH, SERVICE).await;
        let (_, session): (OwnedValue, OwnedObjectPath) = service
            .call("OpenSession", &("plain", Value::from("")))
            .await
            .unwrap();
        session
    }

    /// `CreateItem` of a secret with attributes, in the way libsecret asks for it.
    pub(super) async fn store(
        &self,
        client: &Connection,
        session: &OwnedObjectPath,
        label: &str,
        attributes: &[(&str, &str)],
        secret: &[u8],
        replace: bool,
    ) -> zbus::Result<OwnedObjectPath> {
        let attributes: HashMap<String, String> = attributes
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let properties = HashMap::from([
            (
                "org.freedesktop.Secret.Item.Label".to_owned(),
                OwnedValue::try_from(Value::from(label)).unwrap(),
            ),
            (
                "org.freedesktop.Secret.Item.Attributes".to_owned(),
                OwnedValue::try_from(Value::from(attributes)).unwrap(),
            ),
        ]);
        let wire = (
            session.clone(),
            Vec::<u8>::new(),
            secret.to_vec(),
            "text/plain",
        );
        let collection = self.proxy(client, COLLECTION_PATH, COLLECTION).await;
        let (item, _prompt): (OwnedObjectPath, OwnedObjectPath) = collection
            .call("CreateItem", &(properties, wire, replace))
            .await?;
        Ok(item)
    }

    /// `SearchItems` of the service, the unlocked ones.
    pub(super) async fn search(
        &self,
        client: &Connection,
        attributes: &[(&str, &str)],
    ) -> zbus::Result<Vec<OwnedObjectPath>> {
        let query: HashMap<String, String> = attributes
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let service = self.proxy(client, SERVICE_PATH, SERVICE).await;
        let (found, _locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            service.call("SearchItems", &(query,)).await?;
        Ok(found)
    }

    /// `Item.GetSecret`.
    pub(super) async fn secret(
        &self,
        client: &Connection,
        item: &OwnedObjectPath,
        session: &OwnedObjectPath,
    ) -> zbus::Result<(Vec<u8>, String)> {
        let item = self.proxy(client, item.as_str(), ITEM).await;
        let (_, _, value, content_type): (OwnedObjectPath, Vec<u8>, Vec<u8>, String) =
            item.call("GetSecret", &(session.clone(),)).await?;
        Ok((value, content_type))
    }

    pub(super) fn asked(&self) -> usize {
        self.user.asked.lock().unwrap().len()
    }
}

pub(super) fn error_name(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, _, _) => name.to_string(),
        // The names of the bus itself come back as its own kinds of error.
        zbus::Error::FDO(error) => zbus::DBusError::name(error.as_ref()).to_string(),
        other => format!("{other:?}"),
    }
}
