//! Integration test: `sysdeck-core`'s client against `FirewallService`
//! served on a private bus.

mod common;

use std::sync::{Arc, Mutex};

use common::{AllowAll, Counting, Scripted};
use sysdeck_authz::{AuthError, Authorizer};
use sysdeck_core::{
    daemon::fetch_rules,
    netfilter::{Rule, Verdict},
    wire::{ACTION_FIREWALL_READ, DAEMON_NAME, DAEMON_PATH},
};
use sysdeck_testutil::PrivateBus;
use sysdeckd::{
    service::FirewallService,
    source::{RuleError, RuleSource},
};
use zbus::{Connection, fdo};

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

/// Serves the daemon on its own bus, letting everyone in; keep the returned values alive.
async fn daemon(source: Fake) -> (PrivateBus, Connection, Connection) {
    guarded_daemon(source, AllowAll).await
}

/// Serves the daemon on its own bus behind `authorizer`.
async fn guarded_daemon<S, A>(source: S, authorizer: A) -> (PrivateBus, Connection, Connection)
where
    S: RuleSource + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
{
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name(DAEMON_NAME)
        .serve_at(DAEMON_PATH, FirewallService::new(source, authorizer))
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
    assert_eq!(fetch_rules(&client, false).await.unwrap(), rules);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_rules_is_an_empty_list() {
    let (_bus, _server, client) = daemon(Fake(Ok(vec![]))).await;
    assert!(fetch_rules(&client, false).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn permission_denied_reaches_the_client_as_access_denied() {
    let (_bus, _server, client) = daemon(Fake(Err(RuleError::PermissionDenied))).await;
    let err = fetch_rules(&client, false).await.unwrap_err();
    assert!(
        matches!(&err, zbus::Error::FDO(e) if matches!(**e, zbus::fdo::Error::AccessDenied(_))),
        "{err:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn unsupported_reader_is_reported_as_not_supported() {
    let (_bus, _server, client) = daemon(Fake(Err(RuleError::Unsupported))).await;
    let err = fetch_rules(&client, false).await.unwrap_err();
    assert!(
        matches!(&err, zbus::Error::FDO(e) if matches!(**e, zbus::fdo::Error::NotSupported(_))),
        "{err:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_caller_the_action_and_the_interactive_flag_reach_the_authorizer() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let (_bus, _server, client) = guarded_daemon(Fake(Ok(vec![])), authorizer).await;

    fetch_rules(&client, false).await.unwrap();
    fetch_rules(&client, true).await.unwrap();

    let caller = client.unique_name().unwrap().to_string();
    let action = ACTION_FIREWALL_READ.to_owned();
    assert_eq!(
        *asked.lock().unwrap(),
        [
            (caller.clone(), action.clone(), false),
            (caller, action, true)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_reaches_the_client_as_its_dbus_error_and_no_rules_are_read() {
    let cases = [
        (AuthError::NotAuthorized, "AccessDenied"),
        (
            AuthError::AuthenticationRequired,
            "InteractiveAuthorizationRequired",
        ),
        (AuthError::Failed("no polkit".into()), "Failed"),
    ];
    for (refusal, expected) in cases {
        let reads = Arc::new(Mutex::new(0));
        let authorizer = Scripted::new(Err(refusal));
        let (_bus, _server, client) = guarded_daemon(Counting(reads.clone()), authorizer).await;

        let err = fetch_rules(&client, false).await.unwrap_err();

        let zbus::Error::FDO(error) = err else {
            panic!("not a D-Bus error: {err:?}");
        };
        let got = match *error {
            fdo::Error::AccessDenied(_) => "AccessDenied",
            fdo::Error::InteractiveAuthorizationRequired(_) => "InteractiveAuthorizationRequired",
            fdo::Error::Failed(_) => "Failed",
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(got, expected);
        assert_eq!(*reads.lock().unwrap(), 0, "{expected}: rules were read");
    }
}
