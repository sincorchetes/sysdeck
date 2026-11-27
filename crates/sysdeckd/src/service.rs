//! The `org.sysdeck.Firewall1` D-Bus object.

use sysdeck_core::wire::RuleDto;
use zbus::{fdo, interface};

use crate::source::{RuleError, RuleSource};

pub struct FirewallService<S> {
    source: S,
}

impl<S> FirewallService<S> {
    pub fn new(source: S) -> Self {
        Self { source }
    }
}

#[interface(name = "org.sysdeck.Firewall1")]
impl<S: RuleSource + Send + Sync + 'static> FirewallService<S> {
    /// The active firewall rules.
    async fn list_rules(&self) -> fdo::Result<Vec<RuleDto>> {
        let rules = self.source.rules().await.map_err(to_dbus_error)?;
        Ok(rules.iter().map(RuleDto::from).collect())
    }
}

fn to_dbus_error(error: RuleError) -> fdo::Error {
    let message = error.to_string();
    match error {
        RuleError::PermissionDenied => fdo::Error::AccessDenied(message),
        RuleError::Unsupported => fdo::Error::NotSupported(message),
        RuleError::Failed(_) => fdo::Error::Failed(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_map_to_distinct_dbus_errors() {
        assert!(matches!(
            to_dbus_error(RuleError::PermissionDenied),
            fdo::Error::AccessDenied(_)
        ));
        assert!(matches!(
            to_dbus_error(RuleError::Unsupported),
            fdo::Error::NotSupported(_)
        ));
        assert!(matches!(
            to_dbus_error(RuleError::Failed("x".into())),
            fdo::Error::Failed(_)
        ));
    }

    #[test]
    fn failure_message_keeps_the_reason() {
        let fdo::Error::Failed(message) = to_dbus_error(RuleError::Failed("netlink down".into()))
        else {
            panic!("expected Failed");
        };
        assert!(message.contains("netlink down"), "{message}");
    }
}
