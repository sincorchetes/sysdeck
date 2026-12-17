//! How the keyring asks the user for something: a **prompter** is a program on the session bus
//! that shows a question and gives back the answer, and nothing else. It never reads the vault.
//! The service calls `org.sysdeck.KeyringPrompt1.Ask`; the answer is a secret and so it comes
//! back in a pipe, as every secret of the keyring does.

use std::collections::HashMap;

pub const NAME: &str = "org.sysdeck.KeyringPrompt1";
pub const PATH: &str = "/org/sysdeck/KeyringPrompt1";

/// What is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The password of a vault that is there and locked.
    Unlock,
    /// The password of a vault that is to be made; the prompter asks it twice.
    Create,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unlock => "unlock",
            Self::Create => "create",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Unlock, Self::Create]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

/// The keys of the details of a question. The values are text, the way the bus carries them.
pub mod detail {
    /// Set when the last answer did not open the vault: how many tries are left.
    pub const ATTEMPTS_LEFT: &str = "attempts_left";
    /// Set to `1` when the password of the login changed, so that the one that is asked for is
    /// the previous one, once.
    pub const LOGIN_CHANGED: &str = "login_changed";
}

#[zbus::proxy(
    interface = "org.sysdeck.KeyringPrompt1",
    default_service = "org.sysdeck.KeyringPrompt1",
    default_path = "/org/sysdeck/KeyringPrompt1"
)]
pub trait Prompter {
    /// Shows the question and waits for the user. `true` and the answer in a pipe if the user
    /// answered, `false` and an empty pipe if the user cancelled.
    fn ask(
        &self,
        kind: &str,
        details: HashMap<String, String>,
    ) -> zbus::Result<(bool, zbus::OwnedFd)>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_said_and_read_by_its_word() {
        for kind in [Kind::Unlock, Kind::Create] {
            assert_eq!(Kind::parse(kind.name()), Some(kind));
        }
        assert_eq!(Kind::parse("Unlock"), None);
        assert_eq!(Kind::parse(""), None);
    }
}
