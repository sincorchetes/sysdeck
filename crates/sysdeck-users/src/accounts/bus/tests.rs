//! The client against an AccountsService of its own on a private bus.

use std::{
    fs,
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_testutil::{PrivateBus, TempDir};
use tokio::sync::mpsc;
use zbus::{
    Connection, OwnedObjectPath, fdo, interface,
    message::{Flags, Header},
};

use super::*;

const ROOT: &str = "/org/freedesktop/Accounts";

/// What the fake was asked: the call, and whether polkit was allowed to ask.
type Calls = Arc<Mutex<Vec<(String, bool)>>>;

struct FakeAccounts {
    pub(super) calls: Calls,
    fail: bool,
}

fn interactive(header: &Header<'_>) -> bool {
    header
        .primary()
        .flags()
        .contains(Flags::ALLOW_INTERACTIVE_AUTH)
}

#[interface(name = "org.freedesktop.Accounts")]
impl FakeAccounts {
    fn list_cached_users(&self) -> Vec<OwnedObjectPath> {
        ["User1000", "User1001", "User5", "User1002"]
            .iter()
            .map(|n| OwnedObjectPath::try_from(format!("{ROOT}/{n}")).unwrap())
            .collect()
    }

    fn create_user(
        &self,
        name: String,
        full_name: String,
        kind: i32,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<OwnedObjectPath> {
        self.calls.lock().unwrap().push((
            format!("create {name}|{full_name}|{kind}"),
            interactive(&header),
        ));
        if self.fail {
            return Err(fdo::Error::AccessDenied("Not authorized".into()));
        }
        Ok(OwnedObjectPath::try_from(format!("{ROOT}/User2000")).unwrap())
    }

    fn delete_user(&self, id: i64, remove: bool, #[zbus(header)] header: Header<'_>) {
        self.calls
            .lock()
            .unwrap()
            .push((format!("delete {id} {remove}"), interactive(&header)));
    }

    #[zbus(signal)]
    async fn user_added(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        user: OwnedObjectPath,
    ) -> zbus::Result<()>;
}

struct FakeUser {
    uid: u64,
    name: &'static str,
    system: bool,
    kind: i32,
}

#[interface(name = "org.freedesktop.Accounts.User")]
impl FakeUser {
    #[zbus(property)]
    fn user_name(&self) -> String {
        self.name.into()
    }
    #[zbus(property)]
    fn real_name(&self) -> String {
        format!("{} Real\u{1b}[31m", self.name)
    }
    #[zbus(property)]
    fn uid(&self) -> u64 {
        self.uid
    }
    #[zbus(property)]
    fn account_type(&self) -> i32 {
        self.kind
    }
    #[zbus(property)]
    fn locked(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn home_directory(&self) -> String {
        format!("/home/{}", self.name)
    }
    #[zbus(property)]
    fn shell(&self) -> String {
        "/bin/sh".into()
    }
    #[zbus(property)]
    fn system_account(&self) -> bool {
        self.system
    }
    #[zbus(property)]
    fn login_time(&self) -> i64 {
        1_700_000_000
    }
}

pub(super) struct Fake {
    _bus: PrivateBus,
    _service: Connection,
    _polkit: Connection,
    _etc: TempDir,
    pub(super) bus: Bus,
    pub(super) calls: Calls,
    pub(super) asked: Arc<Mutex<Vec<sysdeck_testutil::Asked>>>,
}

/// The files of accounts of a machine, in a folder of its own for each test and removed with
/// it: the tests here run at once, and with one folder for all of them each began by taking
/// away what another was making.
fn etc() -> TempDir {
    let dir = TempDir::new("users-bus");
    let root = dir.path();
    fs::create_dir_all(root.join("etc")).unwrap();
    fs::write(
        root.join("etc/passwd"),
        "ana:x:1000:100::/home/ana:/bin/sh\nbob:x:1001:100::/home/bob:/bin/sh\n",
    )
    .unwrap();
    fs::write(root.join("etc/group"), "users:x:100:\nwheel:x:10:ana\n").unwrap();
    dir
}

pub(super) async fn fake(fail: bool) -> Fake {
    fake_with_polkit(fail, (true, false)).await
}

/// With a polkit that gives `answer`: authorized, and whether a password is needed.
pub(super) async fn fake_with_polkit(fail: bool, answer: (bool, bool)) -> Fake {
    let bus = PrivateBus::start();
    let (polkit, asked) = sysdeck_testutil::serve_polkit(&bus, answer).await;
    let calls = Calls::default();
    let user = |uid, name, system, kind| FakeUser {
        uid,
        name,
        system,
        kind,
    };
    let service = bus
        .builder()
        .name(SERVICE)
        .serve_at(
            ROOT,
            FakeAccounts {
                calls: calls.clone(),
                fail,
            },
        )
        .serve_at(format!("{ROOT}/User1000"), user(1000, "ana", false, 1))
        .serve_at(format!("{ROOT}/User1001"), user(1001, "bob", false, 0))
        .serve_at(format!("{ROOT}/User5"), user(5, "daemon", false, 0))
        .serve_at(format!("{ROOT}/User1002"), user(1002, "svc", true, 0))
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    let etc = etc();
    Fake {
        _bus: bus,
        _service: service,
        _polkit: polkit,
        bus: Bus::over(client, etc.path().to_owned()),
        _etc: etc,
        calls,
        asked,
    }
}

#[tokio::test]
async fn the_people_are_read_with_their_groups_and_the_system_accounts_are_left_out() {
    let fake = fake(false).await;
    let snapshot = fake.bus.read().await.unwrap();
    let names: Vec<_> = snapshot.users.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(
        names,
        ["ana", "bob"],
        "no uid below 1000, no system account"
    );
    assert!(snapshot.users[0].admin && !snapshot.users[1].admin);
    assert_eq!(snapshot.users[0].gid, Some(100), "from /etc/passwd");
    assert_eq!(snapshot.groups.len(), 2);
    assert_eq!(snapshot.groups[1].members, ["ana"]);
    assert!(!snapshot.users[0].full_name.contains('\u{1b}'), "cleaned");
    assert_eq!(snapshot.users[0].last_login, Some(1_700_000_000));
}

/// Polkit is asked first, with the password if it wants one; the deletion that follows does not
/// let it ask again.
#[tokio::test]
async fn a_user_is_made_and_deleted_with_polkit_allowed_to_ask() {
    let fake = fake(false).await;
    fake.bus
        .act(Action::Create {
            name: "cora".into(),
            full_name: "Cora".into(),
            admin: true,
        })
        .await
        .unwrap();
    fake.bus
        .act(Action::Delete {
            name: "bob".into(),
            home: "/home/bob".into(),
            uid: 1001,
            remove_files: true,
        })
        .await
        .unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            ("create cora|Cora|1".to_owned(), true),
            ("delete 1001 true".to_owned(), false)
        ]
    );
    let asked = fake.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (asked[0].action.as_str(), asked[0].flags),
        (ADMINISTRATION, 1)
    );
}

#[tokio::test]
async fn a_refusal_is_told_in_the_words_of_the_service() {
    let fake = fake(true).await;
    let result = fake
        .bus
        .act(Action::Create {
            name: "cora".into(),
            full_name: String::new(),
            admin: false,
        })
        .await;
    assert_eq!(result, Err(Trouble::Other("Not authorized".into())));
}

#[tokio::test]
async fn no_accounts_service_on_the_bus_is_told_as_such() {
    let bus = PrivateBus::start();
    let etc = etc();
    let client = Bus::over(bus.connect().await, etc.path().to_owned());
    assert_eq!(client.read().await.err(), Some(Trouble::NoService));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signal_of_the_service_is_heard_and_the_watcher_ends_with_its_receiver() {
    let fake = fake(false).await;
    let (sender, mut events) = mpsc::channel(8);
    let bus = Arc::new(fake.bus);
    let watching = tokio::spawn({
        let bus = Arc::clone(&bus);
        async move { bus.watch(sender).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let emitter = zbus::object_server::SignalEmitter::new(&fake._service, ROOT).unwrap();
    FakeAccounts::user_added(
        &emitter,
        OwnedObjectPath::try_from(format!("{ROOT}/User2000")).unwrap(),
    )
    .await
    .unwrap();
    let heard = tokio::time::timeout(Duration::from_secs(3), events.recv()).await;
    assert!(matches!(heard, Ok(Some(()))), "{heard:?}");
    drop(events);
    let ended = tokio::time::timeout(Duration::from_secs(6), watching).await;
    assert!(matches!(ended, Ok(Ok(Ok(())))), "{ended:?}");
}

/// Against the real service of the machine, when there is one: only reading, so nobody's
/// accounts are touched. Where there is none the test says so and goes on.
#[tokio::test]
async fn the_real_service_is_read_into_people_with_a_name_and_a_number() {
    let snapshot = match Bus::default().read().await {
        Ok(snapshot) => snapshot,
        Err(Trouble::NoService) => return eprintln!("no AccountsService here: skipped"),
        Err(other) => return eprintln!("the system said {other:?}: skipped"),
    };
    for user in &snapshot.users {
        assert!(user.uid >= crate::model::FIRST_PERSON, "{user:?}");
        assert!(!user.name.is_empty() && !user.name.chars().any(char::is_control));
    }
    assert!(snapshot.groups.iter().any(|g| g.name == "root") || snapshot.groups.is_empty());
    assert_ne!(snapshot.me, u32::MAX, "who runs sysdeck is known");
}
