//! Read-only nftables ruleset reader over netlink.
//!
//! This is the one documented exception to "D-Bus and systemd only" (see
//! AGENTS.md): firewall rules have no D-Bus API on NixOS `firewall.service`.
//! It only issues `GET` dumps, never modifies anything, and needs
//! `CAP_NET_ADMIN` (granted to the service unit, never to the TUI).

use std::collections::HashSet;

use rustables::{
    Chain, Rule as NftRule, Table, error::QueryError, list_chains_for_table, list_rules_for_chain,
    list_tables,
};
use sysdeck_core::netfilter::Rule;
use tokio::runtime::Handle;

use crate::{
    decode::decode_rule,
    source::{RuleError, RuleSource},
};

// Linux errno values, stable kernel ABI. Netlink acks carry them negated.
const EPERM: i32 = 1;
const EACCES: i32 = 13;

/// The three netlink dumps the reader needs. The real one talks to the kernel;
/// tests use a fake.
trait Backend {
    fn tables(&self) -> Result<Vec<Table>, QueryError>;
    fn chains(&self, table: &Table) -> Result<Vec<Chain>, QueryError>;
    fn rules(&self, chain: &Chain) -> Result<Vec<NftRule>, QueryError>;
}

struct Kernel;

impl Backend for Kernel {
    fn tables(&self) -> Result<Vec<Table>, QueryError> {
        list_tables()
    }

    fn chains(&self, table: &Table) -> Result<Vec<Chain>, QueryError> {
        list_chains_for_table(table)
    }

    fn rules(&self, chain: &Chain) -> Result<Vec<NftRule>, QueryError> {
        list_rules_for_chain(chain)
    }
}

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

fn read_rules(backend: &impl Backend) -> Result<Vec<Rule>, RuleError> {
    let mut rules = Vec::new();
    let mut dumped: HashSet<(String, String)> = HashSet::new();
    for table in backend.tables().map_err(classify)? {
        for chain in backend.chains(&table).map_err(classify)? {
            // rustables always sends its dump requests with the `unspec` family, so one
            // rules dump already returns the rules of every table and chain with these
            // names: `ip filter` and `ip6 filter` come back together, each rule tagged
            // with its own family. Dumping per chain object would repeat them.
            let names = (
                chain.get_table().cloned().unwrap_or_default(),
                chain.get_name().cloned().unwrap_or_default(),
            );
            if dumped.insert(names) {
                rules.extend(rules_of_chain(backend, &chain)?);
            }
        }
    }
    Ok(rules)
}

/// The rules of one chain. A chain rustables cannot decode (for example one that uses
/// `meta pkttype`, which it does not model) is skipped and reported in the journal, so
/// a single odd chain does not hide the whole ruleset.
fn rules_of_chain(backend: &impl Backend, chain: &Chain) -> Result<Vec<Rule>, RuleError> {
    match backend.rules(chain) {
        Ok(rules) => Ok(rules.iter().map(decode_rule).collect()),
        Err(QueryError::ProcessNetlinkError(reason)) => {
            eprintln!(
                "sysdeckd: skipping chain {:?} of table {:?}: {reason}",
                chain.get_name().map(String::as_str).unwrap_or("?"),
                chain.get_table().map(String::as_str).unwrap_or("?"),
            );
            Ok(Vec::new())
        }
        Err(e) => Err(classify(e)),
    }
}

/// Maps a rustables error to ours; missing `CAP_NET_ADMIN` becomes `PermissionDenied`.
fn classify(error: QueryError) -> RuleError {
    let errno = match &error {
        QueryError::NetlinkOpenError(e)
        | QueryError::NetlinkSendError(e)
        | QueryError::NetlinkRecvError(e) => Some(*e as i32),
        QueryError::NetlinkError(ack) => Some(ack.error.abs()),
        _ => None,
    };
    match errno {
        Some(EPERM | EACCES) => RuleError::PermissionDenied,
        _ => RuleError::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use nix::errno::Errno;
    use rustables::{ProtocolFamily, error::DecodeError, expr::Immediate, expr::VerdictKind};

    use super::*;

    #[test]
    fn socket_errors_with_eperm_or_eacces_are_permission_denied() {
        for errno in [Errno::EPERM, Errno::EACCES] {
            assert_eq!(
                classify(QueryError::NetlinkSendError(errno)),
                RuleError::PermissionDenied
            );
            assert_eq!(
                classify(QueryError::NetlinkRecvError(errno)),
                RuleError::PermissionDenied
            );
            assert_eq!(
                classify(QueryError::NetlinkOpenError(errno)),
                RuleError::PermissionDenied
            );
        }
    }

    #[test]
    fn kernel_acks_carry_a_negated_errno() {
        // SAFETY: nlmsgerr is plain old data; all-zero is a valid value.
        let mut ack: rustables::sys::nlmsgerr = unsafe { std::mem::zeroed() };
        ack.error = -EPERM;
        assert_eq!(
            classify(QueryError::NetlinkError(ack)),
            RuleError::PermissionDenied
        );
    }

    #[test]
    fn other_errors_keep_their_message() {
        let got = classify(QueryError::NetlinkSendError(Errno::ENOMEM));
        assert!(
            matches!(&got, RuleError::Failed(m) if m.contains("send")),
            "{got:?}"
        );
        assert!(matches!(
            classify(QueryError::TruncatedSend),
            RuleError::Failed(_)
        ));
    }

    // --- read_rules against a fake kernel ---

    fn table(family: ProtocolFamily, name: &str) -> Table {
        Table::new(family).with_name(name)
    }

    fn chain(family: ProtocolFamily, table: &str, name: &str) -> Chain {
        Chain::new(&Table::new(family).with_name(table)).with_name(name)
    }

    /// One accepting rule per chain, so a decoded rule names the chain it came from.
    fn accept_rule(chain: &Chain) -> NftRule {
        NftRule::new(chain)
            .unwrap()
            .with_expr(Immediate::new_verdict(VerdictKind::Accept))
    }

    struct Fake<T, C, R> {
        tables: T,
        chains: C,
        rules: R,
    }

    impl<T, C, R> Backend for Fake<T, C, R>
    where
        T: Fn() -> Result<Vec<Table>, QueryError>,
        C: Fn(&Table) -> Result<Vec<Chain>, QueryError>,
        R: Fn(&Chain) -> Result<Vec<NftRule>, QueryError>,
    {
        fn tables(&self) -> Result<Vec<Table>, QueryError> {
            (self.tables)()
        }

        fn chains(&self, table: &Table) -> Result<Vec<Chain>, QueryError> {
            (self.chains)(table)
        }

        fn rules(&self, chain: &Chain) -> Result<Vec<NftRule>, QueryError> {
            (self.rules)(chain)
        }
    }

    fn chain_names(rules: &[Rule]) -> Vec<&str> {
        rules.iter().map(|r| r.chain.as_str()).collect()
    }

    #[test]
    fn collects_the_rules_of_every_table_and_chain_in_order() {
        let fake = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| {
                Ok(vec![
                    chain(ProtocolFamily::Ipv4, "filter", "input"),
                    chain(ProtocolFamily::Ipv4, "filter", "forward"),
                ])
            },
            rules: |c: &Chain| Ok(vec![accept_rule(c)]),
        };
        let rules = read_rules(&fake).unwrap();
        assert_eq!(chain_names(&rules), ["input", "forward"]);
    }

    #[test]
    fn a_table_and_chain_name_is_dumped_once_even_when_two_families_share_it() {
        // `ip filter` and `ip6 filter` both have an `input` chain, and rustables returns
        // the chains of both for either table. One rules dump (family `unspec`) already
        // covers both families, so asking per chain object would repeat every rule.
        let dumps = Cell::new(0);
        let fake = Fake {
            tables: || {
                Ok(vec![
                    table(ProtocolFamily::Ipv4, "filter"),
                    table(ProtocolFamily::Ipv6, "filter"),
                ])
            },
            chains: |_: &Table| {
                Ok(vec![
                    chain(ProtocolFamily::Ipv4, "filter", "input"),
                    chain(ProtocolFamily::Ipv6, "filter", "input"),
                ])
            },
            rules: |c: &Chain| {
                dumps.set(dumps.get() + 1);
                Ok(vec![accept_rule(c)])
            },
        };
        assert_eq!(read_rules(&fake).unwrap().len(), 1);
        assert_eq!(dumps.get(), 1);
    }

    #[test]
    fn the_same_chain_name_in_different_tables_is_dumped_separately() {
        let fake = Fake {
            tables: || {
                Ok(vec![
                    table(ProtocolFamily::Ipv4, "filter"),
                    table(ProtocolFamily::Ipv4, "nat"),
                ])
            },
            chains: |t: &Table| {
                let name = t.get_name().cloned().unwrap();
                Ok(vec![chain(ProtocolFamily::Ipv4, &name, "input")])
            },
            rules: |c: &Chain| Ok(vec![accept_rule(c)]),
        };
        let tables: Vec<_> = read_rules(&fake)
            .unwrap()
            .into_iter()
            .map(|r| r.table)
            .collect();
        assert_eq!(tables, ["filter", "nat"]);
    }

    #[test]
    fn an_undecodable_chain_is_skipped_and_the_rest_is_kept() {
        let fake = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| {
                Ok(vec![
                    chain(ProtocolFamily::Ipv4, "filter", "good-1"),
                    chain(ProtocolFamily::Ipv4, "filter", "uses-pkttype"),
                    chain(ProtocolFamily::Ipv4, "filter", "good-2"),
                ])
            },
            rules: |c: &Chain| {
                if c.get_name().map(String::as_str) == Some("uses-pkttype") {
                    Err(QueryError::ProcessNetlinkError(
                        DecodeError::UnknownMetaType(5),
                    ))
                } else {
                    Ok(vec![accept_rule(c)])
                }
            },
        };
        let rules = read_rules(&fake).unwrap();
        assert_eq!(chain_names(&rules), ["good-1", "good-2"]);
    }

    #[test]
    fn a_table_listing_failure_is_reported() {
        let fake = Fake {
            tables: || Err(QueryError::NetlinkRecvError(Errno::EPERM)),
            chains: |_: &Table| Ok(vec![]),
            rules: |_: &Chain| Ok(vec![]),
        };
        assert_eq!(read_rules(&fake), Err(RuleError::PermissionDenied));
    }

    #[test]
    fn a_chain_listing_failure_is_reported() {
        let fake = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| Err(QueryError::NetlinkRecvError(Errno::EACCES)),
            rules: |_: &Chain| Ok(vec![]),
        };
        assert_eq!(read_rules(&fake), Err(RuleError::PermissionDenied));
    }

    #[test]
    fn a_rule_listing_failure_that_is_not_a_decode_error_is_reported() {
        let fake = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| Ok(vec![chain(ProtocolFamily::Ipv4, "filter", "input")]),
            rules: |_: &Chain| Err(QueryError::NetlinkRecvError(Errno::EPERM)),
        };
        assert_eq!(read_rules(&fake), Err(RuleError::PermissionDenied));
    }

    #[test]
    fn no_tables_means_no_rules() {
        let fake = Fake {
            tables: || Ok(vec![]),
            chains: |_: &Table| Ok(vec![]),
            rules: |_: &Chain| Ok(vec![]),
        };
        assert_eq!(read_rules(&fake), Ok(vec![]));
    }
}
