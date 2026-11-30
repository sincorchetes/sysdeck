//! Regression test: the netlink reader served over D-Bus, the way production runs it.
//!
//! zbus runs interface methods on its own executor, outside any Tokio runtime.
//! The reader once called `tokio::task::spawn_blocking` from there and panicked
//! ("there is no reactor running"), so clients only saw a timeout. Testing the
//! reader alone, or the service with a fake source, cannot catch that.

mod common;

use std::time::Duration;

use sysdeck_core::{
    daemon::fetch_rules,
    wire::{DAEMON_NAME, DAEMON_PATH},
};
use sysdeck_testutil::{PrivateBus, has_cap_net_admin};
use sysdeckd::{netlink::NftablesNetlink, service::FirewallService};
use tokio::{runtime::Handle, time::timeout};

#[tokio::test(flavor = "multi_thread")]
async fn the_netlink_reader_answers_over_dbus() {
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name(DAEMON_NAME)
        .serve_at(
            DAEMON_PATH,
            FirewallService::new(NftablesNetlink::new(Handle::current()), common::AllowAll),
        )
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;

    let answer = timeout(Duration::from_secs(10), fetch_rules(&client, false))
        .await
        .expect("the service did not answer: did the method panic?");

    if has_cap_net_admin() {
        answer.expect("a process with CAP_NET_ADMIN must be able to read the rules");
    } else {
        let err = answer.unwrap_err();
        assert!(
            matches!(&err, zbus::Error::FDO(e) if matches!(**e, zbus::fdo::Error::AccessDenied(_))),
            "{err:?}"
        );
    }
}
