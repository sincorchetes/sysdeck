//! Integration test: the rules task against a fake `org.sysdeck.Firewall1` service
//! (or none at all) on a private bus.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_core::{
    netfilter::{Rule, Verdict},
    wire::{DAEMON_NAME, DAEMON_PATH, RuleDto},
};
use sysdeck_firewall::{ID, Message, RulesFailure, tasks};
use sysdeck_panel::{Outbox, Update};
use sysdeck_testutil::PrivateBus;
use tokio::{sync::mpsc, time::timeout};
use zbus::{Connection, fdo, interface};

const WAIT: Duration = Duration::from_secs(5);

enum Reply {
    Rules(Vec<Rule>),
    Denied,
    NeedsAuthentication,
}

/// A fake service: what it answers, and the `interactive` flag of every call it got.
struct FakeFirewall(Reply, Arc<Mutex<Vec<bool>>>);

#[interface(name = "org.sysdeck.Firewall1")]
impl FakeFirewall {
    fn list_rules(&self, interactive: bool) -> fdo::Result<Vec<RuleDto>> {
        self.1.lock().unwrap().push(interactive);
        match &self.0 {
            Reply::Rules(rules) => Ok(rules.iter().map(RuleDto::from).collect()),
            Reply::Denied => Err(fdo::Error::AccessDenied("not authorized".into())),
            Reply::NeedsAuthentication => Err(fdo::Error::InteractiveAuthorizationRequired(
                "authenticate".into(),
            )),
        }
    }
}

fn a_rule() -> Rule {
    Rule {
        family: "ip6".into(),
        table: "filter".into(),
        chain: "nixos-fw".into(),
        iif: Some("tailscale0".into()),
        oif: None,
        not_iif: None,
        not_oif: None,
        protocol: Some("tcp".into()),
        dport: Some(22),
        verdict: Verdict::Jump("nixos-fw-accept".into()),
        packets: 3,
        bytes: 180,
    }
}

/// Runs the rules task on `bus` and returns what it reports to the UI loop.
async fn load_rules(bus: &PrivateBus, interactive: bool) -> Result<Vec<Rule>, RulesFailure> {
    let (tx, mut rx) = mpsc::channel::<Update>(1);
    let task = tasks::rules(bus.connect().await, Outbox::new(ID, tx), interactive);
    tokio::spawn(task);
    let update = timeout(WAIT, rx.recv()).await.expect("timed out").unwrap();
    assert_eq!(update.panel, ID);
    match *update
        .message
        .downcast::<Message>()
        .expect("a firewall message")
    {
        Message::Rules(result) => result,
        Message::Status(_) => panic!("the rules task must not send the status"),
    }
}

/// The fake service on `bus`, and the `interactive` flag of each call it will receive.
async fn serve(bus: &PrivateBus, reply: Reply) -> (Connection, Arc<Mutex<Vec<bool>>>) {
    let calls = Arc::new(Mutex::new(vec![]));
    let server = bus
        .builder()
        .name(DAEMON_NAME)
        .serve_at(DAEMON_PATH, FakeFirewall(reply, calls.clone()))
        .build()
        .await
        .unwrap();
    (server, calls)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rules_reach_the_ui_loop() {
    let bus = PrivateBus::start();
    let (_server, _calls) = serve(&bus, Reply::Rules(vec![a_rule()])).await;
    assert_eq!(load_rules(&bus, false).await, Ok(vec![a_rule()]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_call_is_reported_as_denied() {
    let bus = PrivateBus::start();
    let (_server, _calls) = serve(&bus, Reply::Denied).await;
    assert_eq!(load_rules(&bus, false).await, Err(RulesFailure::Denied));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_that_could_ask_for_a_password_is_reported_as_needing_one() {
    let bus = PrivateBus::start();
    let (_server, _calls) = serve(&bus, Reply::NeedsAuthentication).await;
    assert_eq!(
        load_rules(&bus, false).await,
        Err(RulesFailure::AuthenticationRequired)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_interactive_task_lets_the_service_ask_for_a_password() {
    let bus = PrivateBus::start();
    let (_server, calls) = serve(&bus, Reply::Rules(vec![])).await;

    load_rules(&bus, false).await.unwrap();
    load_rules(&bus, true).await.unwrap();

    assert_eq!(*calls.lock().unwrap(), [false, true]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bus_without_the_service_is_reported_as_unavailable() {
    let bus = PrivateBus::start(); // nobody owns org.sysdeck.Daemon1
    assert_eq!(
        load_rules(&bus, false).await,
        Err(RulesFailure::Unavailable)
    );
}
