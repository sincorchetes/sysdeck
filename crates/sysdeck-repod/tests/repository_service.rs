//! Integration test: `sysdeck-core`'s client against `RepositoryService` on a private bus, with
//! a scripted authorizer, a system of its own on disk and a journal the test reads back.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_audit::Journal;
use sysdeck_authz::{
    AuthError, Authorizer,
    testing::{Scripted, assert_told},
};
use sysdeck_core::{
    daemon::{
        NewRepository, add_repository, delete_apt_source, edit_apt_source, edit_repository,
        remove_repository,
    },
    grant,
    repository::edit::Changes,
    wire::{ACTION_REPOSITORIES, REPOSITORIES_NAME, REPOSITORIES_PATH},
};
use sysdeck_repod::{files::Disk, service::RepositoryService};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

const KEY: &[u8] = include_bytes!("../../sysdeck-core/src/repository/testdata/one.asc");
const FILE: &str = "etc/yum.repos.d/sysdeck-acme.repo";

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    root: PathBuf,
    lines: Lines,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Rig {
    async fn start(
        label: &str,
        os: &str,
        authorizer: impl Authorizer + Send + Sync + 'static,
    ) -> Self {
        let root =
            std::env::temp_dir().join(format!("sysdeck-repos-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in [
            "etc/yum.repos.d",
            "etc/pki/rpm-gpg",
            "etc/apt/sources.list.d",
        ] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("etc/os-release"), format!("ID={os}\n")).unwrap();
        let bus = PrivateBus::start();
        let lines = Lines::default();
        let service = RepositoryService::new(Disk::under(&root), authorizer, lines.clone());
        let server = bus
            .builder()
            .name(REPOSITORIES_NAME)
            .serve_at(REPOSITORIES_PATH, service)
            .build()
            .await
            .unwrap();
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            root,
            lines,
        }
    }

    fn last_line(&self) -> String {
        self.lines.0.lock().unwrap().last().cloned().unwrap()
    }
}

fn acme(url: &str) -> NewRepository {
    NewRepository {
        name: "acme".into(),
        url: url.into(),
        suite: String::new(),
        components: vec![],
        signed_metadata: true,
        key: KEY.to_vec(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_a_yes_from_polkit_a_repository_is_added_and_removed() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start("yes", "fedora", authorizer).await;
    add_repository(&rig.client, &acme("https://e.org/r"), true)
        .await
        .unwrap();
    assert!(rig.root.join(FILE).exists());
    assert!(
        rig.last_line().contains("with key 4B50 3113"),
        "{}",
        rig.last_line()
    );
    assert!(rig.last_line().ends_with("done"));
    remove_repository(&rig.client, "acme", true).await.unwrap();
    assert!(!rig.root.join(FILE).exists());
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2, "each change is asked for");
    assert!(
        asked
            .iter()
            .all(|(_, action, i)| action == ACTION_REPOSITORIES && *i)
    );
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    let removed = [("change", "remove repository acme")];
    assert_told(&told, 1, &removed, policy, ACTION_REPOSITORIES);
    let told = told.lock().unwrap();
    let added: Vec<_> = told[0].pairs().collect();
    let [("change", added)] = added[..] else {
        panic!("{added:?}")
    };
    let begins = "add repository acme from https://e.org/r with key 4B50 3113";
    assert!(added.starts_with(begins), "{added}");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_authentication_nothing_is_touched() {
    for refusal in [AuthError::NotAuthorized, AuthError::AuthenticationRequired] {
        let rig = Rig::start("no", "fedora", Scripted::new(Err(refusal))).await;
        let added = add_repository(&rig.client, &acme("https://e.org/r"), false).await;
        assert!(added.is_err());
        assert!(!rig.root.join(FILE).exists());
        assert!(!rig.root.join("etc/pki/rpm-gpg/sysdeck-acme.asc").exists());
        assert!(rig.last_line().contains("refused"));

        fs::write(rig.root.join(FILE), "there").unwrap();
        assert!(remove_repository(&rig.client, "acme", false).await.is_err());
        assert!(rig.root.join(FILE).exists());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_a_repository_is_refused_before_polkit_is_asked() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start("bad", "fedora", authorizer).await;
    let bad_url = add_repository(&rig.client, &acme("http://e.org"), true).await;
    let bad_key = NewRepository {
        key: b"nonsense".to_vec(),
        ..acme("https://e.org/r")
    };
    let bad_key = add_repository(&rig.client, &bad_key, true).await;
    let bad_name = remove_repository(&rig.client, "../passwd", true).await;
    assert!(bad_url.is_err() && bad_key.is_err() && bad_name.is_err());
    assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declarative_system_takes_none() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start("nixos", "nixos", authorizer).await;
    let added = add_repository(&rig.client, &acme("https://e.org/r"), true).await;
    assert!(added.is_err() && asked.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_that_is_there_is_edited_only_with_a_yes() {
    let changes = Changes(vec![("name".into(), "Mine".into())]);
    let old = "[epel]\nname=EPEL\nmetalink=https://m/\ngpgcheck=1\n";
    for (answer, edited) in [(Ok(()), true), (Err(AuthError::NotAuthorized), false)] {
        let authorizer = Scripted::new(answer);
        let told = authorizer.told.clone();
        let rig = Rig::start(&format!("edit-{edited}"), "fedora", authorizer).await;
        let file = rig.root.join("etc/yum.repos.d/epel.repo");
        fs::write(&file, old).unwrap();
        let result = edit_repository(&rig.client, "epel", &changes, true).await;
        assert_eq!(result.is_ok(), edited);
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text != old, edited, "{text}");
        assert!(rig.last_line().contains("edit repository epel"));
        let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
        let change = [("change", "edit repository epel: name=Mine")];
        assert_told(&told, 0, &change, policy, ACTION_REPOSITORIES);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_that_cannot_be_written_asks_nobody() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start("edit-bad", "fedora", authorizer).await;
    fs::write(rig.root.join("etc/yum.repos.d/a.repo"), "[a]\n").unwrap();
    let address = |url: &str| Changes(vec![("baseurl".into(), url.into())]);
    let key = Changes(vec![("gpgcheck".into(), "0".into())]);
    for (id, changes) in [
        ("a", address("http://plain/")),
        ("a", Changes::default()),
        ("a", key),
        ("none", address("https://e.org/")),
    ] {
        assert!(
            edit_repository(&rig.client, id, &changes, true)
                .await
                .is_err()
        );
    }
    assert!(asked.lock().unwrap().is_empty());
}

/// The folders as they are before `sysdeck-grant enable repod`: not the service's to write in.
#[tokio::test(flavor = "multi_thread")]
async fn folders_that_were_not_given_to_the_service_are_said_by_the_name_of_the_error() {
    use std::os::unix::fs::PermissionsExt;
    let rig = Rig::start("ungranted", "fedora", Scripted::new(Ok(()))).await;
    let folders = ["etc/yum.repos.d", "etc/pki/rpm-gpg"].map(|folder| rig.root.join(folder));
    for folder in &folders {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o555)).unwrap();
    }
    let refused = add_repository(&rig.client, &acme("https://e.org/r"), true)
        .await
        .unwrap_err();
    for folder in &folders {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert!(grant::REPOSITORIES.is_refusal(&refused), "{refused:?}");
    assert!(refused.to_string().contains("sysdeck-grant enable repod"));
    assert!(!rig.root.join(FILE).exists());
}

const LINE: &str = "deb http://deb.example/debian stable main\n";

#[tokio::test(flavor = "multi_thread")]
async fn an_apt_repository_is_edited_and_deleted_only_with_a_yes() {
    let changes = Changes(vec![("Suites".into(), "trixie".into())]);
    for (answer, yes) in [(Ok(()), true), (Err(AuthError::NotAuthorized), false)] {
        let rig = Rig::start(&format!("apt-{yes}"), "debian", Scripted::new(answer)).await;
        let file = rig.root.join("etc/apt/sources.list");
        fs::write(&file, LINE).unwrap();
        let edited = edit_apt_source(&rig.client, "sources.list", LINE, &changes, true).await;
        assert_eq!(edited.is_ok(), yes);
        let now = fs::read_to_string(&file).unwrap();
        assert_eq!(now.contains("trixie"), yes, "{now}");
        assert!(rig.last_line().contains("edit apt repository"));
        let deleted = delete_apt_source(&rig.client, "sources.list", &now, true).await;
        assert_eq!(deleted.is_ok(), yes);
        assert_eq!(fs::read_to_string(&file).unwrap().is_empty(), yes);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_apt_cannot_take_or_does_not_have_asks_nobody() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start("apt-bad", "ubuntu", authorizer).await;
    fs::write(rig.root.join("etc/apt/sources.list"), LINE).unwrap();
    let trust = Changes(vec![("Trusted".into(), "yes".into())]);
    let suite = Changes(vec![("Suites".into(), "x".into())]);
    for (file, was, changes) in [
        ("sources.list", LINE, &trust),
        ("sources.list", "deb http://gone/ x y\n", &suite),
        ("../passwd", LINE, &suite),
    ] {
        let edited = edit_apt_source(&rig.client, file, was, changes, true).await;
        assert!(edited.is_err(), "{file}");
    }
    assert!(
        delete_apt_source(&rig.client, "sources.list", "deb x", true)
            .await
            .is_err()
    );
    assert!(asked.lock().unwrap().is_empty());
}
