//! Walks the nftables tables and decodes their rules into the sysdeck model.

use rustables::{Table, error::QueryError};
use sysdeck_core::netfilter::Rule;

use crate::{
    backend::{Backend, classify},
    decode::decode_rule,
    source::RuleError,
};

/// Every active rule, in every family: one dump per table, asked in the table's family.
pub(crate) fn read_rules(backend: &impl Backend) -> Result<Vec<Rule>, RuleError> {
    let mut rules = Vec::new();
    for table in backend.tables().map_err(classify)? {
        rules.extend(rules_of_table(backend, &table)?);
    }
    Ok(rules)
}

/// One dump for the whole table. If rustables cannot decode something in it (it does not
/// model every expression), fall back to chain by chain so only that chain is lost.
fn rules_of_table(backend: &impl Backend, table: &Table) -> Result<Vec<Rule>, RuleError> {
    match backend.table_rules(table) {
        Ok(rules) => Ok(rules.iter().map(decode_rule).collect()),
        Err(QueryError::ProcessNetlinkError(reason)) => {
            let name = table.get_name().cloned().unwrap_or_default();
            eprintln!(
                "sysdeckd: cannot decode {:?} table {name:?} in one dump ({reason}); \
                 reading it chain by chain",
                table.family()
            );
            rules_chain_by_chain(backend, table)
        }
        Err(e) => Err(classify(e)),
    }
}

fn rules_chain_by_chain(backend: &impl Backend, table: &Table) -> Result<Vec<Rule>, RuleError> {
    let mut rules = Vec::new();
    // The chain listing covers every same-named table; keep this table's family only.
    let chains = backend.chains(table).map_err(classify)?;
    for chain in chains.iter().filter(|c| c.family() == table.family()) {
        match backend.chain_rules(chain) {
            Ok(found) => rules.extend(found.iter().map(decode_rule)),
            Err(QueryError::ProcessNetlinkError(reason)) => {
                let name = chain.get_name().cloned().unwrap_or_default();
                eprintln!("sysdeckd: skipping chain {name:?}: {reason}");
            }
            Err(e) => return Err(classify(e)),
        }
    }
    Ok(rules)
}

#[cfg(test)]
mod tests;
