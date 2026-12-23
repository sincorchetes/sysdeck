//! The netlink dumps the reader needs, and the mapping of their errors.

use rustables::{
    Chain, ProtocolFamily, Rule as NftRule, Table, error::QueryError, list_chains_for_table,
    list_tables, query::list_objects_in_family, sys::NFT_MSG_GETRULE,
};

use crate::source::RuleError;

// Linux errno values, stable kernel ABI. Netlink acks carry them negated.
const EPERM: i32 = 1;
const EACCES: i32 = 13;

/// The dumps the reader asks the kernel for. The real one is [`Kernel`]; tests use a fake.
///
/// Rules are always asked for with the family of their table: with the `unspec` family
/// the kernel returns only the `ip` rules, never the `ip6` ones.
pub(crate) trait Backend {
    fn tables(&self) -> Result<Vec<Table>, QueryError>;

    /// The chains called like `table`, in every family; use [`Chain::family`] to tell them apart.
    fn chains(&self, table: &Table) -> Result<Vec<Chain>, QueryError>;

    /// The rules of one table, in that table's family.
    fn table_rules(&self, table: &Table) -> Result<Vec<NftRule>, QueryError>;

    /// The rules of one chain, in that chain's family.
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

    fn table_rules(&self, table: &Table) -> Result<Vec<NftRule>, QueryError> {
        // Only the table name in the filter: the kernel walks every chain of the table.
        let filter = NftRule::default().with_table(table.get_name().cloned().unwrap_or_default());
        dump_rules(table.family(), &filter)
    }

    fn chain_rules(&self, chain: &Chain) -> Result<Vec<NftRule>, QueryError> {
        dump_rules(chain.family(), &NftRule::new(chain)?)
    }
}

fn dump_rules(family: ProtocolFamily, filter: &NftRule) -> Result<Vec<NftRule>, QueryError> {
    let mut rules = Vec::new();
    list_objects_in_family(
        NFT_MSG_GETRULE as u16,
        family,
        &|rule: NftRule, rules: &mut Vec<NftRule>| {
            rules.push(rule);
            Ok(())
        },
        Some(filter),
        &mut rules,
    )?;
    Ok(rules)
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
        // The kernel's answer is plain old data with public fields: only the error matters here.
        let ack = rustables::sys::nlmsgerr {
            error: -EPERM,
            msg: rustables::sys::nlmsghdr {
                nlmsg_len: 0,
                nlmsg_type: 0,
                nlmsg_flags: 0,
                nlmsg_seq: 0,
                nlmsg_pid: 0,
            },
        };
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
