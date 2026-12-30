//! Hands the password of the login to the keyring of the user, once, when the session starts.
//! The login manager starts it as the user, with the password on its input; it waits for the bus
//! of the session, asks the keyring to open with it, and ends. Whatever it finds is said in one
//! line and is **not** a failure of the login (`docs/design/keyring.md`, "Stage 6").
//!
//! The password is never in an argument, a variable, a file or a message: it comes on the input,
//! is held in memory that is wiped, and goes to the keyring in a pipe.

pub mod bus;
pub mod input;

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub use bus::Failure;

/// How long the bus of the session is waited for: the manager of the user starts after the PAM
/// session opens, and takes a few seconds.
pub const WAIT_FOR_THE_BUS: Duration = Duration::from_secs(30);
/// What was found, for the one line that is said.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The keyring is open.
    Unlocked,
    /// The user has no keyring: nothing is started.
    NoKeyring,
    /// The bus of the session did not come.
    NoBus,
    /// The keyring did not open: the password of the login is not the one of its way in. If it
    /// has a way in for the login, it keeps the password and asks for the previous one.
    NotOpened,
    Failed(String),
}

impl Outcome {
    /// The one line that is said of it, with no password and nothing that came from outside.
    pub fn say(&self) -> String {
        match self {
            Self::Unlocked => "the keyring is open".to_owned(),
            Self::NoKeyring => "there is no keyring".to_owned(),
            Self::NoBus => "the bus of the session did not come".to_owned(),
            Self::NotOpened => "the password of the login did not open the keyring".to_owned(),
            Self::Failed(why) => format!("the keyring could not be asked: {why}"),
        }
    }

    /// Whether this is what was hoped for or at least nothing to mend: the keyring is open, or
    /// there is none.
    pub fn is_fine(&self) -> bool {
        matches!(self, Self::Unlocked | Self::NoKeyring)
    }
}

/// Where things are, for this user.
pub struct Plan {
    /// The folder of the vault, if it can be known.
    pub folder: Option<PathBuf>,
    /// The address of the bus of the session, if it can be known.
    pub address: Option<String>,
    pub wait: Duration,
    /// What makes the memory of this process private: done at the door of the keyring, between
    /// its two looks (`bus::connect_as_owner`). The program's is `keep_memory_private`.
    pub private: fn(),
}

/// The vault of the user is there: a regular file in the folder.
pub fn has_keyring(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder.join("main.vault")).is_ok_and(|meta| meta.is_file())
}

/// The address of the bus of a session whose runtime folder is `runtime`, if that is a folder
/// that is named in full.
pub fn address_of(runtime: Option<PathBuf>) -> Option<String> {
    let runtime = runtime.filter(|path| path.is_absolute())?;
    Some(format!("unix:path={}", runtime.join("bus").display()))
}

/// Does it: finds the keyring, waits for the bus, and asks it to open with `password`.
pub async fn hand_over(password: &str, plan: &Plan) -> Outcome {
    hand_over_after(plan, || Ok(password)).await
}

/// The same, with the password **fetched only after the keyring has told this program to be an
/// owner**. `give` is where the program makes its memory private and reads the password: it
/// runs after the keyring knows the program, which it could not tell any more afterwards (see
/// `bus::connect_as_owner`), and before the password exists in this process.
pub async fn hand_over_after<P: AsRef<str>>(
    plan: &Plan,
    give: impl FnOnce() -> Result<P, Outcome>,
) -> Outcome {
    let Some(folder) = &plan.folder else {
        return Outcome::NoKeyring;
    };
    if !has_keyring(folder) {
        return Outcome::NoKeyring;
    }
    let Some(address) = &plan.address else {
        return Outcome::NoBus;
    };
    if !bus::wait_for(address, plan.wait).await {
        return Outcome::NoBus;
    }
    let connection = match bus::connect_as_owner(address, plan.private).await {
        Ok(connection) => connection,
        Err(Failure::NoKeyring) => return Outcome::NoKeyring,
        Err(Failure::NotOpened) => return Outcome::NotOpened,
        Err(Failure::Other(why)) => return Outcome::Failed(why),
    };
    let password = match give() {
        Ok(password) => password,
        Err(outcome) => return outcome,
    };
    match bus::unlock_on(&connection, password.as_ref()).await {
        Ok(()) => Outcome::Unlocked,
        Err(Failure::NotOpened) => Outcome::NotOpened,
        Err(Failure::NoKeyring) => Outcome::NoKeyring,
        Err(Failure::Other(why)) => Outcome::Failed(why),
    }
}

#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod tests;
