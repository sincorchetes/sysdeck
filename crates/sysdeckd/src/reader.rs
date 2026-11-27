//! Walks the nftables tables and decodes their rules into the sysdeck model.

use std::collections::HashSet;

use rustables::{Table, error::QueryError};
use sysdeck_core::netfilter::Rule;

use crate::{
    backend::{Backend, classify},
    decode::decode_rule,
    source::RuleError,
};

/// Every active rule, in every family, one table name at a time.
pub(crate) fn read_rules(backend: &impl Backend) -> Result<Vec<Rule>, RuleError> {
    let mut rules = Vec::new();
    let mut dumped: HashSet<String> = HashSet::new();
    for table in backend.tables().map_err(classify)? {
        // `ip filter` and `ip6 filter` share a name, and one dump covers both.
        let name = table.get_name().cloned().unwrap_or_default();
        if dumped.insert(name.clone()) {
            rules.extend(rules_of_table(backend, &table, &name)?);
        }
    }
    Ok(rules)
}

/// One dump for the whole table. If rustables cannot decode something in it (it does not
/// model every expression), fall back to chain by chain so only that chain is lost; the
/// fallback only sees the first family of the table, which the journal line says.
fn rules_of_table(
    backend: &impl Backend,
    table: &Table,
    name: &str,
) -> Result<Vec<Rule>, RuleError> {
    match backend.table_rules(name) {
        Ok(rules) => Ok(rules.iter().map(decode_rule).collect()),
        Err(QueryError::ProcessNetlinkError(reason)) => {
            eprintln!(
                "sysdeckd: cannot decode table {name:?} in one dump ({reason}); \
                 reading it chain by chain, which only covers its first family"
            );
            rules_chain_by_chain(backend, table)
        }
        Err(e) => Err(classify(e)),
    }
}

fn rules_chain_by_chain(backend: &impl Backend, table: &Table) -> Result<Vec<Rule>, RuleError> {
    let mut rules = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for chain in backend.chains(table).map_err(classify)? {
        // The chain dump returns the chains of every same-named table, so a chain
        // name can come up once per family.
        let name = chain.get_name().cloned().unwrap_or_default();
        if !seen.insert(name.clone()) {
            continue;
        }
        match backend.chain_rules(&chain) {
            Ok(found) => rules.extend(found.iter().map(decode_rule)),
            Err(QueryError::ProcessNetlinkError(reason)) => {
                eprintln!("sysdeckd: skipping chain {name:?}: {reason}");
            }
            Err(e) => return Err(classify(e)),
        }
    }
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use nix::errno::Errno;
    use rustables::{
        Chain, ProtocolFamily, Rule as NftRule,
        error::DecodeError,
        expr::{Immediate, VerdictKind},
    };

    use super::*;

    fn table(family: ProtocolFamily, name: &str) -> Table {
        Table::new(family).with_name(name)
    }

    fn chain(family: ProtocolFamily, table: &str, name: &str) -> Chain {
        Chain::new(&Table::new(family).with_name(table)).with_name(name)
    }

    /// One accepting rule in the given chain, so a decoded rule names where it came from.
    fn accept_rule(chain: &Chain) -> NftRule {
        NftRule::new(chain)
            .unwrap()
            .with_expr(Immediate::new_verdict(VerdictKind::Accept))
    }

    fn undecodable() -> QueryError {
        QueryError::ProcessNetlinkError(DecodeError::UnknownMetaType(5))
    }

    struct Fake<T, C, TR, CR> {
        tables: T,
        chains: C,
        table_rules: TR,
        chain_rules: CR,
    }

    impl<T, C, TR, CR> Backend for Fake<T, C, TR, CR>
    where
        T: Fn() -> Result<Vec<Table>, QueryError>,
        C: Fn(&Table) -> Result<Vec<Chain>, QueryError>,
        TR: Fn(&str) -> Result<Vec<NftRule>, QueryError>,
        CR: Fn(&Chain) -> Result<Vec<NftRule>, QueryError>,
    {
        fn tables(&self) -> Result<Vec<Table>, QueryError> {
            (self.tables)()
        }

        fn chains(&self, table: &Table) -> Result<Vec<Chain>, QueryError> {
            (self.chains)(table)
        }

        fn table_rules(&self, table: &str) -> Result<Vec<NftRule>, QueryError> {
            (self.table_rules)(table)
        }

        fn chain_rules(&self, chain: &Chain) -> Result<Vec<NftRule>, QueryError> {
            (self.chain_rules)(chain)
        }
    }

    fn families(rules: &[Rule]) -> Vec<&str> {
        rules.iter().map(|r| r.family.as_str()).collect()
    }

    fn chain_names(rules: &[Rule]) -> Vec<&str> {
        rules.iter().map(|r| r.chain.as_str()).collect()
    }

    #[test]
    fn one_dump_per_table_name_returns_every_family() {
        // `ip filter` and `ip6 filter` share a name: one dump, both families come back.
        let dumps = Cell::new(0);
        let fake = Fake {
            tables: || {
                Ok(vec![
                    table(ProtocolFamily::Ipv4, "filter"),
                    table(ProtocolFamily::Ipv6, "filter"),
                ])
            },
            chains: |_: &Table| Ok(vec![]),
            table_rules: |_: &str| {
                dumps.set(dumps.get() + 1);
                Ok(vec![
                    accept_rule(&chain(ProtocolFamily::Ipv4, "filter", "input")),
                    accept_rule(&chain(ProtocolFamily::Ipv6, "filter", "input")),
                ])
            },
            chain_rules: |_: &Chain| Ok(vec![]),
        };
        let rules = read_rules(&fake).unwrap();
        assert_eq!(families(&rules), ["ip", "ip6"]);
        assert_eq!(dumps.get(), 1);
    }

    #[test]
    fn tables_with_different_names_are_dumped_separately_in_order() {
        let fake = Fake {
            tables: || {
                Ok(vec![
                    table(ProtocolFamily::Ipv4, "filter"),
                    table(ProtocolFamily::Ipv4, "nat"),
                ])
            },
            chains: |_: &Table| Ok(vec![]),
            table_rules: |name: &str| {
                Ok(vec![accept_rule(&chain(ProtocolFamily::Ipv4, name, "c"))])
            },
            chain_rules: |_: &Chain| Ok(vec![]),
        };
        let tables: Vec<_> = read_rules(&fake)
            .unwrap()
            .into_iter()
            .map(|r| r.table)
            .collect();
        assert_eq!(tables, ["filter", "nat"]);
    }

    #[test]
    fn an_undecodable_table_is_read_chain_by_chain() {
        let fake = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| {
                Ok(vec![
                    chain(ProtocolFamily::Ipv4, "filter", "input"),
                    chain(ProtocolFamily::Ipv4, "filter", "forward"),
                ])
            },
            table_rules: |_: &str| Err(undecodable()),
            chain_rules: |c: &Chain| Ok(vec![accept_rule(c)]),
        };
        assert_eq!(
            chain_names(&read_rules(&fake).unwrap()),
            ["input", "forward"]
        );
    }

    #[test]
    fn the_fallback_skips_a_bad_chain_and_dumps_a_shared_chain_name_once() {
        let dumps = Cell::new(0);
        let fake = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| {
                Ok(vec![
                    chain(ProtocolFamily::Ipv4, "filter", "good"),
                    chain(ProtocolFamily::Ipv6, "filter", "good"),
                    chain(ProtocolFamily::Ipv4, "filter", "bad"),
                ])
            },
            table_rules: |_: &str| Err(undecodable()),
            chain_rules: |c: &Chain| {
                if c.get_name().map(String::as_str) == Some("bad") {
                    return Err(undecodable());
                }
                dumps.set(dumps.get() + 1);
                Ok(vec![accept_rule(c)])
            },
        };
        assert_eq!(chain_names(&read_rules(&fake).unwrap()), ["good"]);
        assert_eq!(dumps.get(), 1);
    }

    #[test]
    fn a_table_dump_failure_that_is_not_a_decode_error_is_reported() {
        let fake = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| Ok(vec![]),
            table_rules: |_: &str| Err(QueryError::NetlinkRecvError(Errno::EPERM)),
            chain_rules: |_: &Chain| Ok(vec![]),
        };
        assert_eq!(read_rules(&fake), Err(RuleError::PermissionDenied));
    }

    #[test]
    fn a_table_listing_failure_is_reported() {
        let fake = Fake {
            tables: || Err(QueryError::NetlinkRecvError(Errno::EPERM)),
            chains: |_: &Table| Ok(vec![]),
            table_rules: |_: &str| Ok(vec![]),
            chain_rules: |_: &Chain| Ok(vec![]),
        };
        assert_eq!(read_rules(&fake), Err(RuleError::PermissionDenied));
    }

    #[test]
    fn fallback_chain_listing_and_dump_failures_are_reported() {
        let chains_fail = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| Err(QueryError::NetlinkRecvError(Errno::EACCES)),
            table_rules: |_: &str| Err(undecodable()),
            chain_rules: |_: &Chain| Ok(vec![]),
        };
        assert_eq!(read_rules(&chains_fail), Err(RuleError::PermissionDenied));

        let dump_fails = Fake {
            tables: || Ok(vec![table(ProtocolFamily::Ipv4, "filter")]),
            chains: |_: &Table| Ok(vec![chain(ProtocolFamily::Ipv4, "filter", "input")]),
            table_rules: |_: &str| Err(undecodable()),
            chain_rules: |_: &Chain| Err(QueryError::NetlinkRecvError(Errno::EPERM)),
        };
        assert_eq!(read_rules(&dump_fails), Err(RuleError::PermissionDenied));
    }

    #[test]
    fn no_tables_means_no_rules() {
        let fake = Fake {
            tables: || Ok(vec![]),
            chains: |_: &Table| Ok(vec![]),
            table_rules: |_: &str| Ok(vec![]),
            chain_rules: |_: &Chain| Ok(vec![]),
        };
        assert_eq!(read_rules(&fake), Ok(vec![]));
    }
}
