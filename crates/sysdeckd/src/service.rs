//! The `org.sysdeck.Firewall1` D-Bus object.

use sysdeck_core::wire::{ACTION_FIREWALL_READ, RuleDto};
use zbus::{fdo, interface, message::Header};

use crate::{
    authorizer::{Authorizer, require},
    source::{RuleError, RuleSource},
};

pub struct FirewallService<S, A> {
    source: S,
    authorizer: A,
}

impl<S, A> FirewallService<S, A> {
    pub fn new(source: S, authorizer: A) -> Self {
        Self { source, authorizer }
    }
}

#[interface(name = "org.sysdeck.Firewall1")]
impl<S, A> FirewallService<S, A>
where
    S: RuleSource + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
{
    /// The active firewall rules, for a caller that polkit lets read them.
    /// `interactive` allows asking the user to authenticate.
    async fn list_rules(
        &self,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<RuleDto>> {
        require(&self.authorizer, &header, ACTION_FIREWALL_READ, interactive).await?;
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
