//! The service on a private bus, with a worker of its own behind a real Unix socket.

use std::sync::{Arc, Mutex};

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, testing::Scripted};
use sysdeck_core::{
    daemon::run_zfs,
    wire::{
        ACTION_ZFS_DESTROY, ACTION_ZFS_KEY, ACTION_ZFS_MANAGE, ACTION_ZFS_READ, ZFS_NAME, ZFS_PATH,
    },
    zfs::{Class, Request},
};
use sysdeck_testutil::PrivateBus;
use sysdeck_zfsd::{service::ZfsService, worker::SocketWorker};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixListener,
};
use zbus::Connection;

type Seen = Arc<Mutex<Vec<String>>>;

#[derive(Clone, Default)]
struct Lines(Seen);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

struct Rig {
    dir: std::path::PathBuf,
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    asked: Seen,
    questions: Arc<Mutex<Vec<(String, String, bool)>>>,
    lines: Lines,
}

/// The service, with polkit answering `answer` and a worker that lists one pool.
async fn rig(name: &str, answer: Result<(), AuthError>) -> Rig {
    let dir = std::env::temp_dir().join(format!("sysdeck-zfs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let asked = Seen::default();
    // One socket for each class, as the units set up, and each says which one it was.
    for class in Class::ALL {
        let listener = UnixListener::bind(class.socket(&dir)).unwrap();
        let seen = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = String::new();
                stream.read_to_string(&mut request).await.unwrap();
                seen.lock()
                    .unwrap()
                    .push(format!("{}:{request}", class.word()));
                stream
                    .write_all(b"ok\npool\ttank\tONLINE\t100\t40\t7\tnone requested\n")
                    .await
                    .unwrap();
            }
        });
    }
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let polkit = Scripted::new(answer);
    let questions = polkit.asked.clone();
    let service = ZfsService::new(SocketWorker::new(&dir), polkit, lines.clone());
    let server = bus
        .builder()
        .name(ZFS_NAME)
        .serve_at(ZFS_PATH, service)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Rig {
        dir,
        _bus: bus,
        _server: server,
        client,
        asked,
        questions,
        lines,
    }
}

fn request(fields: &[&str]) -> Request {
    Request::from_fields(fields).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_polkit_allows_reaches_the_worker_with_the_action_it_needs_and_is_noted() {
    let rig = rig("allowed", Ok(())).await;
    let listing = run_zfs(&rig.client, &Request::List, false).await.unwrap();
    assert_eq!(listing.pools[0].name, "tank");
    run_zfs(&rig.client, &request(&["create-dataset", "tank/a"]), true)
        .await
        .unwrap();
    run_zfs(
        &rig.client,
        &request(&["destroy-dataset", "tank/a", "5"]),
        true,
    )
    .await
    .unwrap();
    assert_eq!(
        *rig.asked.lock().unwrap(),
        [
            "read:list\n",
            "dataset:create-dataset\ttank/a\n",
            "destroy:destroy-dataset\ttank/a\t5\n"
        ]
    );
    let actions: Vec<_> = rig
        .questions
        .lock()
        .unwrap()
        .iter()
        .map(|(_, action, interactive)| (action.clone(), *interactive))
        .collect();
    assert_eq!(
        actions,
        [
            (ACTION_ZFS_READ.to_owned(), false),
            (ACTION_ZFS_MANAGE.to_owned(), true),
            (ACTION_ZFS_DESTROY.to_owned(), true)
        ]
    );
    assert_eq!(rig.lines.0.lock().unwrap().len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_never_reaches_the_worker() {
    let rig = rig("refused", Err(AuthError::NotAuthorized)).await;
    let destroy = request(&["destroy-snapshot", "tank/a@b", "5"]);
    assert!(run_zfs(&rig.client, &destroy, true).await.is_err());
    assert!(rig.asked.lock().unwrap().is_empty());
    assert!(rig.lines.0.lock().unwrap()[0].contains("refused"));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_allowed_is_refused_before_polkit_is_asked() {
    let rig = rig("invalid", Ok(())).await;
    for fields in [
        vec!["destroy-pool", "tank", "1"],
        vec!["export", "-f", "1"],
        vec!["create-dataset", "tank/-r"],
        Vec::new(),
    ] {
        let body = (fields, false);
        let call = rig.client.call_method(
            Some(ZFS_NAME),
            ZFS_PATH,
            Some("org.sysdeck.Zfs1"),
            "Run",
            &body,
        );
        assert!(call.await.is_err());
    }
    assert!(rig.questions.lock().unwrap().is_empty());
    assert!(rig.asked.lock().unwrap().is_empty());
    assert_eq!(rig.lines.0.lock().unwrap().len(), 4, "each is noted");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passphrase_reaches_only_the_key_class_and_never_the_journal() {
    let rig = rig("secret", Ok(())).await;
    let secret = "correct horse battery";
    for fields in [
        ["create-encrypted", "tank/a", secret].as_slice(),
        ["load-key", "tank/a", "5", secret].as_slice(),
    ] {
        run_zfs(&rig.client, &request(fields), true).await.unwrap();
    }
    let asked = rig.asked.lock().unwrap();
    assert!(
        asked.iter().all(|line| line.starts_with("key:")),
        "{asked:?}"
    );
    assert!(
        asked.iter().all(|line| line.contains(secret)),
        "the runner is given it"
    );
    let lines = rig.lines.0.lock().unwrap();
    assert_eq!(lines.len(), 2);
    assert!(!lines.iter().any(|line| line.contains(secret)), "{lines:?}");
    assert!(lines.iter().all(|line| line.contains("<hidden>")));
    let questions = rig.questions.lock().unwrap();
    assert!(
        questions
            .iter()
            .all(|(_, action, _)| action == ACTION_ZFS_KEY)
    );
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
