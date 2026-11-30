//! Integration test: the rules task against a fake `org.sysdeck.Firewall1` service
//! (or none at all) on a private bus.

use std::time::Duration;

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
}

struct FakeFirewall(Reply);

#[interface(name = "org.sysdeck.Firewall1")]
impl FakeFirewall {
    fn list_rules(&self, _interactive: bool) -> fdo::Result<Vec<RuleDto>> {
        match &self.0 {
            Reply::Rules(rules) => Ok(rules.iter().map(RuleDto::from).collect()),
            Reply::Denied => Err(fdo::Error::AccessDenied("not in wheel".into())),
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
async fn load_rules(bus: &PrivateBus) -> Result<Vec<Rule>, RulesFailure> {
    let (tx, mut rx) = mpsc::channel::<Update>(1);
    tokio::spawn(tasks::rules(bus.connect().await, Outbox::new(ID, tx)));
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

async fn serve(bus: &PrivateBus, reply: Reply) -> Connection {
    bus.builder()
        .name(DAEMON_NAME)
        .serve_at(DAEMON_PATH, FakeFirewall(reply))
        .build()
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rules_reach_the_ui_loop() {
    let bus = PrivateBus::start();
    let _server = serve(&bus, Reply::Rules(vec![a_rule()])).await;
    assert_eq!(load_rules(&bus).await, Ok(vec![a_rule()]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_call_is_reported_as_denied() {
    let bus = PrivateBus::start();
    let _server = serve(&bus, Reply::Denied).await;
    assert_eq!(load_rules(&bus).await, Err(RulesFailure::Denied));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bus_without_the_service_is_reported_as_unavailable() {
    let bus = PrivateBus::start(); // nobody owns org.sysdeck.Daemon1
    assert_eq!(load_rules(&bus).await, Err(RulesFailure::Unavailable));
}
