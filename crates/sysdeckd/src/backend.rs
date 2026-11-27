//! The netlink dumps the reader needs, and the mapping of their errors.

use rustables::{
    Chain, Rule as NftRule, Table, error::QueryError, list_chains_for_table, list_rules_for_chain,
    list_tables, query::list_objects_with_data, sys::NFT_MSG_GETRULE,
};

use crate::source::RuleError;

// Linux errno values, stable kernel ABI. Netlink acks carry them negated.
const EPERM: i32 = 1;
const EACCES: i32 = 13;

/// The dumps the reader asks the kernel for. The real one is [`Kernel`]; tests use a fake.
///
/// rustables sends every dump request with the `unspec` family and cannot change it.
/// What that returns depends on the filter, which is why there are two rule dumps.
pub(crate) trait Backend {
    fn tables(&self) -> Result<Vec<Table>, QueryError>;
    fn chains(&self, table: &Table) -> Result<Vec<Chain>, QueryError>;

    /// The rules of every table called `table`, in every family (`ip filter` and
    /// `ip6 filter` together), each rule tagged with its own family.
    fn table_rules(&self, table: &str) -> Result<Vec<NftRule>, QueryError>;

    /// The rules of one chain. With a table *and* a chain in the filter the kernel
    /// stops after the first matching table, so this only ever sees one family.
    fn chain_rules(&self, chain: &Chain) -> Result<Vec<NftRule>, QueryError>;
}

pub(crate) struct Kernel;

impl Backend for Kernel {
    fn tables(&self) -> Result<Vec<Table>, QueryError> {
        list_tables()
    }

    fn chains(&self, table: &Table) -> Result<Vec<Chain>, QueryError> {
        list_chains_for_table(table)
    }

    fn table_rules(&self, table: &str) -> Result<Vec<NftRule>, QueryError> {
        let mut rules = Vec::new();
        // A filter with only the table name makes the kernel walk every table with that
        // name and every chain in it.
        let filter = NftRule::default().with_table(table);
        list_objects_with_data(
            NFT_MSG_GETRULE as u16,
            &|rule: NftRule, rules: &mut Vec<NftRule>| {
                rules.push(rule);
                Ok(())
            },
            Some(&filter),
            &mut rules,
        )?;
        Ok(rules)
    }

    fn chain_rules(&self, chain: &Chain) -> Result<Vec<NftRule>, QueryError> {
        list_rules_for_chain(chain)
    }
}

/// Maps a rustables error to ours; missing `CAP_NET_ADMIN` becomes `PermissionDenied`.
pub(crate) fn classify(error: QueryError) -> RuleError {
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
    use nix::errno::Errno;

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
}
