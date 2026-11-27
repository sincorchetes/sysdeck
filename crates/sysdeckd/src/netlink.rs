//! Read-only nftables ruleset reader over netlink.
//!
//! This is the one documented exception to "D-Bus and systemd only" (see
//! AGENTS.md): firewall rules have no D-Bus API on NixOS `firewall.service`.
//! It only issues `GET` dumps, never modifies anything, and needs
//! `CAP_NET_ADMIN` (granted to the service unit, never to the TUI).

use sysdeck_core::netfilter::Rule;
use tokio::runtime::Handle;

use crate::{
    backend::Kernel,
    reader::read_rules,
    source::{RuleError, RuleSource},
};

pub struct NftablesNetlink {
    runtime: Handle,
}

impl NftablesNetlink {
    /// `runtime` is the Tokio runtime that runs the blocking netlink calls.
    ///
    /// It is passed in, not looked up, because zbus runs interface methods on its own
    /// executor, outside any Tokio context, where `tokio::task::spawn_blocking` panics.
    pub fn new(runtime: Handle) -> Self {
        Self { runtime }
    }
}

impl RuleSource for NftablesNetlink {
    async fn rules(&self) -> Result<Vec<Rule>, RuleError> {
        // rustables is synchronous and blocks on the netlink socket.
        self.runtime
            .spawn_blocking(|| read_rules(&Kernel))
            .await
            .map_err(|e| RuleError::Failed(e.to_string()))?
    }
}
