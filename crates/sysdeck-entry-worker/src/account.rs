//! The account of the user who is in, as the databases of the system say (through NSS: files,
//! sssd, LDAP). It is looked up **after** PAM, with the name PAM gives back, never before: an
//! unknown user must take the same path as a known one.
//!
//! Their groups are not here: `sysdeck-session-exec` reads them when it drops to the user.

use std::{error::Error, fmt, io, path::PathBuf};

use nix::unistd::User;
use sysdeck_pam::UserName;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub uid: u32,
    pub home: PathBuf,
    pub shell: PathBuf,
}

pub trait Accounts {
    fn find(&self, name: &str) -> io::Result<Option<Account>>;
}

pub struct SystemAccounts;

impl Accounts for SystemAccounts {
    fn find(&self, name: &str) -> io::Result<Option<Account>> {
        let user = User::from_name(name).map_err(io::Error::from)?;
        Ok(user.map(|user| Account {
            uid: user.uid.as_raw(),
            home: user.dir,
            shell: user.shell,
        }))
    }
}

/// Why there is no session for a user that PAM let in.
#[derive(Debug)]
pub enum AccountError {
    Unknown,
    /// Nobody logs in as uid 0 (decision D4). The PAM stack and the helper refuse it too.
    Root,
    Lookup(io::Error),
}

impl fmt::Display for AccountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown => f.write_str("the user does not exist"),
            Self::Root => f.write_str("nobody logs in as uid 0"),
            Self::Lookup(error) => write!(f, "looking up the user failed: {error}"),
        }
    }
}

impl Error for AccountError {}

/// The account to start a session for.
pub fn account_of(accounts: &impl Accounts, user: &UserName) -> Result<Account, AccountError> {
    let account = accounts
        .find(user.as_str())
        .map_err(AccountError::Lookup)?
        .ok_or(AccountError::Unknown)?;
    if account.uid == 0 {
        return Err(AccountError::Root);
    }
    Ok(account)
}

#[cfg(test)]
mod tests;
