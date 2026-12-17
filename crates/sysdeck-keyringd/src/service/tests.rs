use std::{collections::HashMap, fs, io::Read, path::PathBuf, sync::Arc};

use futures_util::StreamExt;
use sysdeck_testutil::PrivateBus;
use sysdeck_vault::crypto::Params;
use zbus::{Connection, OwnedFd, Proxy};

use super::*;
use crate::{pipe, state::State};

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
pub(super) const PASSWORD: &str = "correct horse";

pub(super) struct Fixture {
    pub(super) _bus: PrivateBus,
    pub(super) _server: Connection,
    folder: PathBuf,
    pub(super) shared: Arc<Shared>,
    pub(super) client: Proxy<'static>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

pub(super) async fn fixture(label: &str) -> Fixture {
    let bus = PrivateBus::start();
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-keyringd-bus-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Service::new(shared.clone()))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    let client = Proxy::new(&bus.connect().await, NAME, PATH, NAME)
        .await
        .unwrap();
    Fixture {
        _bus: bus,
        _server: server,
        folder,
        shared,
        client,
    }
}

pub(super) fn fd(text: &str) -> OwnedFd {
    pipe::give(text).unwrap().into()
}

fn bytes_fd(bytes: &[u8]) -> OwnedFd {
    use std::io::Write;
    let (read, write) = rustix::pipe::pipe().unwrap();
    std::fs::File::from(write).write_all(bytes).unwrap();
    read.into()
}

pub(super) fn error_name(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, _, _) => name.to_string(),
        other => format!("{other:?}"),
    }
}

fn read_all(fd: OwnedFd) -> String {
    let mut text = String::new();
    std::fs::File::from(std::os::fd::OwnedFd::from(fd))
        .read_to_string(&mut text)
        .unwrap();
    text
}

pub(super) async fn create(fixture: &Fixture) {
    fixture
        .client
        .call::<_, _, ()>("Create", &(fd(PASSWORD),))
        .await
        .unwrap();
}

async fn add(fixture: &Fixture, kind: &str, name: &str, secret: &str) -> String {
    let attributes = HashMap::from([("user".to_owned(), "ana".to_owned())]);
    fixture
        .client
        .call("Add", &(kind, name, attributes, fd(secret), fd("a note")))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn it_says_whether_there_is_a_vault_and_whether_it_is_unlocked() {
    let fixture = fixture("status").await;
    let status: (bool, bool) = fixture.client.call("Status", &()).await.unwrap();
    assert_eq!(status, (false, false));
    create(&fixture).await;
    let status: (bool, bool) = fixture.client.call("Status", &()).await.unwrap();
    assert_eq!(status, (true, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_vault_is_not_made() {
    let fixture = fixture("twice").await;
    create(&fixture).await;
    let error = fixture
        .client
        .call::<_, _, ()>("Create", &(fd(PASSWORD),))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Exists"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_added_is_listed_and_its_secret_comes_in_a_pipe() {
    let fixture = fixture("add").await;
    create(&fixture).await;
    let id = add(&fixture, "password", "bank", "s3cret").await;
    let rows: Vec<(String, String, String, HashMap<String, String>)> =
        fixture.client.call("List", &()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].0.as_str(), rows[0].1.as_str(), rows[0].2.as_str()),
        (id.as_str(), "password", "bank")
    );
    assert_eq!(rows[0].3["user"], "ana");
    let secret: OwnedFd = fixture.client.call("GetSecret", &(&id,)).await.unwrap();
    assert_eq!(read_all(secret), "s3cret");
    let notes: OwnedFd = fixture.client.call("GetNotes", &(&id,)).await.unwrap();
    assert_eq!(read_all(notes), "a note");
}

#[tokio::test(flavor = "multi_thread")]
async fn changing_and_deleting_work_by_id() {
    let fixture = fixture("change").await;
    create(&fixture).await;
    let id = add(&fixture, "password", "bank", "old").await;
    fixture
        .client
        .call::<_, _, ()>(
            "Change",
            &(
                &id,
                "bank 2",
                HashMap::<String, String>::new(),
                fd("new"),
                fd(""),
            ),
        )
        .await
        .unwrap();
    let secret: OwnedFd = fixture.client.call("GetSecret", &(&id,)).await.unwrap();
    assert_eq!(read_all(secret), "new");
    fixture
        .client
        .call::<_, _, ()>("Delete", &(&id,))
        .await
        .unwrap();
    let error = fixture
        .client
        .call::<_, _, ()>("Delete", &(&id,))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Missing"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_code_of_a_one_time_entry_comes_with_the_seconds_it_lasts() {
    let fixture = fixture("code").await;
    create(&fixture).await;
    let id = add(&fixture, "totp", "mail", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").await;
    let (code, left): (String, u32) = fixture.client.call("Code", &(&id,)).await.unwrap();
    assert_eq!(code.len(), 6);
    assert!((1..=30).contains(&left));
}

#[tokio::test(flavor = "multi_thread")]
async fn locking_says_so_and_a_locked_keyring_gives_nothing() {
    let fixture = fixture("lock").await;
    create(&fixture).await;
    let id = add(&fixture, "password", "bank", "s3cret").await;
    let mut signals = fixture.client.receive_signal("Locked").await.unwrap();
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    assert!(signals.next().await.is_some());
    for method in ["List"] {
        let error = fixture
            .client
            .call::<_, _, Vec<(String, String, String, HashMap<String, String>)>>(method, &())
            .await
            .unwrap_err();
        assert!(error_name(&error).ends_with("Locked"), "{error:?}");
    }
    let error = fixture
        .client
        .call::<_, _, OwnedFd>("GetSecret", &(&id,))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Locked"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn locking_what_is_locked_says_nothing_and_unlocking_says_it() {
    let fixture = fixture("unlock").await;
    create(&fixture).await;
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let mut unlocked = fixture.client.receive_signal("Unlocked").await.unwrap();
    let error = fixture
        .client
        .call::<_, _, ()>("Unlock", &(fd("wrong"),))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Password"), "{error:?}");
    fixture
        .client
        .call::<_, _, ()>("Unlock", &(fd(PASSWORD),))
        .await
        .unwrap();
    assert!(unlocked.next().await.is_some());
    assert!(fixture.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_text_or_not_a_kind_is_refused() {
    let fixture = fixture("refused").await;
    create(&fixture).await;
    let attributes = HashMap::<String, String>::new();
    let error = fixture
        .client
        .call::<_, _, String>(
            "Add",
            &(
                "password",
                "bank",
                attributes.clone(),
                bytes_fd(&[0xff, 0xfe]),
                fd(""),
            ),
        )
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Invalid"), "{error:?}");
    let error = fixture
        .client
        .call::<_, _, String>("Add", &("nonsense", "bank", attributes, fd("x"), fd("")))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Invalid"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_password_opens_and_the_old_one_does_not() {
    let fixture = fixture("password").await;
    create(&fixture).await;
    fixture
        .client
        .call::<_, _, ()>("SetPassword", &(fd("another one"),))
        .await
        .unwrap();
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    assert!(
        fixture
            .client
            .call::<_, _, ()>("Unlock", &(fd(PASSWORD),))
            .await
            .is_err()
    );
    fixture
        .client
        .call::<_, _, ()>("Unlock", &(fd("another one"),))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_command_to_lock_locks_the_running_service() {
    let fixture = fixture("command").await;
    create(&fixture).await;
    let client = fixture._bus.connect().await;
    ask_to_lock(&client).await.unwrap();
    assert!(!fixture.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn touching_says_someone_is_there_and_is_fine_when_locked() {
    let fixture = fixture("touch").await;
    fixture.client.call::<_, _, ()>("Touch", &()).await.unwrap();
    create(&fixture).await;
    fixture.client.call::<_, _, ()>("Touch", &()).await.unwrap();
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    fixture.client.call::<_, _, ()>("Touch", &()).await.unwrap();
}
