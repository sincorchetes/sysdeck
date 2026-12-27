//! The service on a private bus, with a worker of its own behind a real Unix socket.

use std::sync::{Arc, Mutex};

use sysdeck_audit::Journal;
use sysdeck_authz::{
    AuthError, Details,
    testing::{Scripted, assert_told},
};
use sysdeck_core::{
    daemon::{add_ufw_rule, delete_ufw_rule, list_ufw_rules},
    ufw::NewRule,
    wire::{ACTION_UFW_MANAGE, ACTION_UFW_READ, UFW_NAME, UFW_PATH},
};
use sysdeck_testutil::PrivateBus;
use sysdeck_ufwd::{service::UfwService, worker::SocketWorker};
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
    told: Arc<Mutex<Vec<Details>>>,
    lines: Lines,
}

/// The service, with polkit answering `answer` and a worker that lists one rule.
async fn rig(name: &str, answer: Result<(), AuthError>) -> Rig {
    let socket = std::env::temp_dir().join(format!("sysdeck-ufw-{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).unwrap();
    let asked = Seen::default();
    let seen = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = String::new();
            stream.read_to_string(&mut request).await.unwrap();
            seen.lock().unwrap().push(request);
            stream.write_all(b"ok\nallow 22/tcp\n").await.unwrap();
        }
    });
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let polkit = Scripted::new(answer);
    let questions = polkit.asked.clone();
    let told = polkit.told.clone();
    let service = UfwService::new(SocketWorker::new(socket), polkit, lines.clone());
    let server = bus
        .builder()
        .name(UFW_NAME)
        .serve_at(UFW_PATH, service)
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
        told,
        lines,
    }
}

fn web() -> NewRule {
    NewRule::parse("allow", "in", "80", "tcp", "").unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_polkit_allows_reaches_the_worker_and_is_noted() {
    let rig = rig("allowed", Ok(())).await;
    let rules = add_ufw_rule(&rig.client, &web(), true).await.unwrap();
    assert_eq!(rules, ["allow 22/tcp"]);
    list_ufw_rules(&rig.client, false).await.unwrap();
    delete_ufw_rule(&rig.client, "allow 22/tcp", true)
        .await
        .unwrap();
    assert_eq!(
        *rig.asked.lock().unwrap(),
        [
            "add\tallow\tin\t80\ttcp\tany\n",
            "list\n",
            "delete\tallow 22/tcp\n"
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
            (ACTION_UFW_MANAGE.to_owned(), true),
            (ACTION_UFW_READ.to_owned(), false),
            (ACTION_UFW_MANAGE.to_owned(), true)
        ]
    );
    assert_eq!(rig.lines.0.lock().unwrap().len(), 3);
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    let added = format!("add ufw rule {}", web().args().join(" "));
    let added = [("change", added.as_str())];
    assert_told(&rig.told, 0, &added, policy, ACTION_UFW_MANAGE);
    assert_told(&rig.told, 1, &[], policy, ACTION_UFW_READ);
    let deleted = [("change", "delete ufw rule allow 22/tcp")];
    assert_told(&rig.told, 2, &deleted, policy, ACTION_UFW_MANAGE);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_never_reaches_the_worker() {
    let rig = rig("refused", Err(AuthError::NotAuthorized)).await;
    assert!(add_ufw_rule(&rig.client, &web(), true).await.is_err());
    assert!(rig.asked.lock().unwrap().is_empty());
    assert!(rig.lines.0.lock().unwrap()[0].contains("refused"));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_a_rule_is_refused_before_polkit_is_asked() {
    let rig = rig("invalid", Ok(())).await;
    assert!(
        delete_ufw_rule(&rig.client, "--force reset", true)
            .await
            .is_err()
    );
    assert!(rig.questions.lock().unwrap().is_empty());
    assert!(rig.asked.lock().unwrap().is_empty());
}
