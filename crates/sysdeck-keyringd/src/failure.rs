//! What the service answers when it cannot do what it was asked, by the name of the error: the
//! words of the message are for people, the name is for programs.

use zbus::DBusError;

use crate::{prompt, state};

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.sysdeck.Keyring1.Error")]
pub enum Failure {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoVault(String),
    Exists(String),
    Locked(String),
    Password(String),
    Missing(String),
    /// The last slot of the vault cannot go.
    LastSlot(String),
    /// The vault file was written by another program since it was unlocked: nothing was saved.
    Changed(String),
    Invalid(String),
    Failed(String),
    /// The user closed the question.
    Cancelled(String),
    /// There is no window to ask in: no prompter runs and none could be started.
    NoPrompter(String),
    TooManyTries(String),
    /// The program that asked is not one of sysdeck's, or could not be told.
    NotOwner(String),
}

impl From<prompt::Refused> for Failure {
    fn from(refused: prompt::Refused) -> Self {
        use prompt::Refused::*;
        match refused {
            Cancelled => Self::Cancelled("the question was closed".into()),
            NoPrompter => Self::NoPrompter("there is no window to ask in".into()),
            TooManyTries => Self::TooManyTries("every password was wrong".into()),
            State(_) => Self::Failed("the vault could not be opened".into()),
        }
    }
}

impl From<state::Error> for Failure {
    fn from(error: state::Error) -> Self {
        use state::Error::*;
        match error {
            NoVault => Self::NoVault("there is no vault yet".into()),
            VaultExists => Self::Exists("there is a vault already".into()),
            Locked => Self::Locked("the keyring is locked".into()),
            Password => Self::Password("that password opens nothing".into()),
            Missing => Self::Missing("there is no such entry".into()),
            LastSlot => Self::LastSlot("the last way in cannot be taken away".into()),
            Changed => Self::Changed(
                "the vault file changed since it was unlocked; nothing was saved".into(),
            ),
            Invalid(part) => Self::Invalid(format!("not allowed: {part:?}")),
            Vault(_) | Store(_) | Interrupted => {
                Self::Failed("the vault could not be read or written".into())
            }
        }
    }
}
