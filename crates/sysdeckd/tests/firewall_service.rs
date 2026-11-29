//! Integration test: `sysdeck-core`'s client against `FirewallService`
//! served on a private bus.

use sysdeck_core::{
    daemon::fetch_rules,
    netfilter::{Rule, Verdict},
    wire::{DAEMON_NAME, DAEMON_PATH},
};
use sysdeck_testutil::PrivateBus;
use sysdeckd::{
    service::FirewallService,
    source::{RuleError, RuleSource},
};
use zbus::Connection;

struct Fake(Result<Vec<Rule>, RuleError>);

impl RuleSource for Fake {
    async fn rules(&self) -> Result<Vec<Rule>, RuleError> {
        self.0.clone()
    }
}

fn ssh_rule() -> Rule {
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

/// Serves the daemon on its own bus; keep the returned values alive.
async fn daemon(source: Fake) -> (PrivateBus, Connection, Connection) {
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name(DAEMON_NAME)
        .serve_at(DAEMON_PATH, FirewallService::new(source))
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    (bus, server, client)
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_rules_over_dbus() {
    let rules = vec![
        ssh_rule(),
        Rule {
            iif: None,
            dport: None,
            ..ssh_rule()
        },
    ];
    let (_bus, _server, client) = daemon(Fake(Ok(rules.clone()))).await;
    assert_eq!(fetch_rules(&client).await.unwrap(), rules);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_rules_is_an_empty_list() {
    let (_bus, _server, client) = daemon(Fake(Ok(vec![]))).await;
    assert!(fetch_rules(&client).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn permission_denied_reaches_the_client_as_access_denied() {
    let (_bus, _server, client) = daemon(Fake(Err(RuleError::PermissionDenied))).await;
    let err = fetch_rules(&client).await.unwrap_err();
    assert!(
        matches!(&err, zbus::Error::FDO(e) if matches!(**e, zbus::fdo::Error::AccessDenied(_))),
        "{err:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn unsupported_reader_is_reported_as_not_supported() {
    let (_bus, _server, client) = daemon(Fake(Err(RuleError::Unsupported))).await;
    let err = fetch_rules(&client).await.unwrap_err();
    assert!(
        matches!(&err, zbus::Error::FDO(e) if matches!(**e, zbus::fdo::Error::NotSupported(_))),
        "{err:?}"
    );
}
