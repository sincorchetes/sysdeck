//! Where firewall rules come from. The D-Bus service only knows this trait,
//! so the privileged reader (nftables netlink) can be swapped or faked.

use std::{fmt, future::Future};

use sysdeck_core::netfilter::Rule;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleError {
    /// The process lacks the privileges to read the rules.
    PermissionDenied,
    /// No reader is available on this system.
    Unsupported,
    Failed(String),
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied => f.write_str("permission denied reading firewall rules"),
            Self::Unsupported => f.write_str("reading firewall rules is not supported yet"),
            Self::Failed(reason) => write!(f, "could not read firewall rules: {reason}"),
        }
    }
}

impl std::error::Error for RuleError {}

pub trait RuleSource {
    fn rules(&self) -> impl Future<Output = Result<Vec<Rule>, RuleError>> + Send;
}

/// Placeholder until the netlink reader lands: always reports `Unsupported`,
/// so clients never mistake "cannot read" for "no rules".
pub struct Unsupported;

impl RuleSource for Unsupported {
    async fn rules(&self) -> Result<Vec<Rule>, RuleError> {
        Err(RuleError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unsupported_source_fails_instead_of_reporting_no_rules() {
        assert_eq!(Unsupported.rules().await, Err(RuleError::Unsupported));
    }

    #[test]
    fn errors_display_a_useful_message() {
        assert!(
            RuleError::PermissionDenied
                .to_string()
                .contains("permission")
        );
        assert!(RuleError::Unsupported.to_string().contains("not supported"));
        assert!(
            RuleError::Failed("boom".into())
                .to_string()
                .contains("boom")
        );
    }
}
