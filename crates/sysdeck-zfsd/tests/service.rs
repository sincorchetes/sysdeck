//! The service on a private bus, with a worker of its own behind a real Unix socket.

use std::sync::{Arc, Mutex};

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, testing::Scripted};
use sysdeck_core::{
    daemon::run_zfs,
    wire::{ACTION_ZFS_DESTROY, ACTION_ZFS_MANAGE, ACTION_ZFS_READ, ZFS_NAME, ZFS_PATH},
    zfs::Request,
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
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    asked: Seen,
    questions: Arc<Mutex<Vec<(String, String, bool)>>>,
    lines: Lines,
}

/// The service, with polkit answering `answer` and a worker that lists one pool.
async fn rig(name: &str, answer: Result<(), AuthError>) -> Rig {
    let socket = std::env::temp_dir().join(format!("sysdeck-zfs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).unwrap();
    let asked = Seen::default();
    let seen = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = String::new();
            stream.read_to_string(&mut request).await.unwrap();
            seen.lock().unwrap().push(request);
            stream
                .write_all(b"ok\npool\ttank\tONLINE\t100\t40\t7\tnone requested\n")
                .await
                .unwrap();
        }
    });
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let polkit = Scripted::new(answer);
    let questions = polkit.asked.clone();
    let service = ZfsService::new(SocketWorker::new(socket), polkit, lines.clone());
    let server = bus
        .builder()
        .name(ZFS_NAME)
        .serve_at(ZFS_PATH, service)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Rig {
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
            "list\n",
            "create-dataset\ttank/a\n",
            "destroy-dataset\ttank/a\t5\n"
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
