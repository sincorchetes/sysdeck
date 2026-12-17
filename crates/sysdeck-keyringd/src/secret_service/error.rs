//! What the Secret Service answers when it cannot do what it was asked: the names that the
//! specification and the bus define, so that libsecret and the others know what happened.

use zbus::DBusError;

use crate::{access::Refusal, state};

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.freedesktop")]
pub enum Failure {
    #[zbus(error)]
    ZBus(zbus::Error),
    #[zbus(name = "DBus.Error.AccessDenied")]
    AccessDenied(String),
    #[zbus(name = "DBus.Error.NotSupported")]
    NotSupported(String),
    #[zbus(name = "DBus.Error.InvalidArgs")]
    InvalidArgs(String),
    #[zbus(name = "DBus.Error.Failed")]
    Failed(String),
    #[zbus(name = "Secret.Error.IsLocked")]
    IsLocked(String),
    #[zbus(name = "Secret.Error.NoSession")]
    NoSession(String),
    #[zbus(name = "Secret.Error.NoSuchObject")]
    NoSuchObject(String),
}

impl From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Denied => Self::AccessDenied("this program may not use the secrets".into()),
            Refusal::Locked => Self::IsLocked("the keyring is locked".into()),
        }
    }
}

impl From<state::Error> for Failure {
    fn from(error: state::Error) -> Self {
        use state::Error::*;
        match error {
            Locked => Self::IsLocked("the keyring is locked".into()),
            Missing => Self::NoSuchObject("there is no such item".into()),
            Invalid(_) => Self::InvalidArgs("the item is not allowed".into()),
            NoVault | VaultExists | Password | LastSlot | Vault(_) | Store(_) | Interrupted => {
                Self::Failed("the keyring could not be read or written".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use zbus::DBusError;

    use super::*;

    #[test]
    fn each_answer_has_the_name_that_the_clients_know() {
        let name = |failure: Failure| failure.name().to_string();
        assert_eq!(
            name(Failure::from(Refusal::Denied)),
            "org.freedesktop.DBus.Error.AccessDenied"
        );
        assert_eq!(
            name(Failure::from(Refusal::Locked)),
            "org.freedesktop.Secret.Error.IsLocked"
        );
        assert_eq!(
            name(Failure::from(state::Error::Missing)),
            "org.freedesktop.Secret.Error.NoSuchObject"
        );
        assert_eq!(
            name(Failure::from(state::Error::Locked)),
            "org.freedesktop.Secret.Error.IsLocked"
        );
        assert_eq!(
            name(Failure::NotSupported(String::new())),
            "org.freedesktop.DBus.Error.NotSupported"
        );
        assert_eq!(
            name(Failure::NoSession(String::new())),
            "org.freedesktop.Secret.Error.NoSession"
        );
        assert_eq!(
            name(Failure::from(state::Error::Password)),
            "org.freedesktop.DBus.Error.Failed"
        );
    }
}
