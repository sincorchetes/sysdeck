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
    /// Whether a program may read or write the secrets of the keyring (the Secret Service). Not
    /// a password: the answer is a [`Verdict`].
    Allow,
    /// The new password of the login, once, asked after the vault was opened with the previous
    /// one: the keyring writes it into the `login` slot only if it is the one the login gave.
    /// Its answer is believed, so it is asked only of the installed prompter, like `Allow`.
    Login,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unlock => "unlock",
            Self::Create => "create",
            Self::Allow => "allow",
            Self::Login => "login",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Unlock, Self::Create, Self::Allow, Self::Login]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

/// What the user says to an `allow` question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Yes, until the program leaves the bus or the keyring locks.
    Once,
    /// Yes, and it is kept.
    Always,
    /// No, and it is kept.
    Never,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Always => "always",
            Self::Never => "never",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        [Self::Once, Self::Always, Self::Never]
            .into_iter()
            .find(|verdict| verdict.word() == word)
    }
}

/// What a program wants to do, as the box of an `allow` question says it; what the user answers
/// is kept for that action only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Read,
    Write,
}

impl Action {
    pub fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        [Self::Read, Self::Write]
            .into_iter()
            .find(|action| action.word() == word)
    }
}

/// The keys of the details of a question. The values are text, the way the bus carries them.
pub mod detail {
    /// Set when the last answer did not open the vault: how many tries are left.
    pub const ATTEMPTS_LEFT: &str = "attempts_left";
    /// Set to `1` when the password of the login changed, so that the one that is asked for is
    /// the previous one, once.
    pub const LOGIN_CHANGED: &str = "login_changed";
    /// Of an `allow` question: the path of the executable that asks, and what it wants
    /// ([`super::Action`]).
    pub const PROGRAM: &str = "program";
    pub const ACTION: &str = "action";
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
        for kind in [Kind::Unlock, Kind::Create, Kind::Allow, Kind::Login] {
            assert_eq!(Kind::parse(kind.name()), Some(kind));
        }
        assert_eq!(Kind::Login.name(), "login");
        assert_eq!(Kind::parse("Unlock"), None);
        assert_eq!(Kind::parse(""), None);
    }

    #[test]
    fn the_answers_and_the_actions_are_said_and_read_by_their_words() {
        for verdict in [Verdict::Once, Verdict::Always, Verdict::Never] {
            assert_eq!(Verdict::parse(verdict.word()), Some(verdict));
        }
        for action in [Action::Read, Action::Write] {
            assert_eq!(Action::parse(action.word()), Some(action));
        }
        assert_eq!(Verdict::parse("Always"), None);
        assert_eq!(Verdict::parse(""), None);
        assert_eq!(Action::parse("delete"), None);
        assert_eq!(
            [
                Verdict::Once.word(),
                Verdict::Always.word(),
                Verdict::Never.word()
            ],
            ["once", "always", "never"]
        );
    }
}
