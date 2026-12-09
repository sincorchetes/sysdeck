//! Why a step of a login failed, told in a way that gives the user no more than they may know.
//!
//! A failure has a **kind**, which the manager may act on and show, and the **raw code** of PAM,
//! which only goes to the journal. `Display` never shows the code. An unknown user and a wrong
//! password are the same kind from the same step, so nothing here can tell them apart (audit M-1);
//! only after the user is in can their account be told apart, which is their own information.
//!
//! The values are those of `_pam_types.h` of Linux-PAM. A code that is not known is
//! [`Kind::Unavailable`]: it is never taken for a success or for a rejection.

use std::{error::Error, fmt};

const PAM_PERM_DENIED: i32 = 6;
const PAM_AUTH_ERR: i32 = 7;
const PAM_USER_UNKNOWN: i32 = 10;
const PAM_MAXTRIES: i32 = 11;
const PAM_NEW_AUTHTOK_REQD: i32 = 12;
const PAM_ACCT_EXPIRED: i32 = 13;
const PAM_ABORT: i32 = 26;

/// The steps whose failure is a [`Failure`]; the account has its own, [`AccountFailure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// `pam_start`: nothing can be rejected yet.
    Start,
    Authenticate,
    Session,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The user is not let in: a wrong answer, an unknown user, too many tries, or a module
    /// that said no. Only the authentication gives this.
    Rejected,
    /// The login service could not do it: the system is wrong, not the user.
    Unavailable,
    /// PAM asks for the login to end now.
    Aborted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failure {
    kind: Kind,
    code: i32,
}

impl Failure {
    /// `Ok` for a success (code 0), the failure for anything else.
    pub fn check(step: Step, code: i32) -> Result<(), Self> {
        let kind = match code {
            0 => return Ok(()),
            PAM_ABORT => Kind::Aborted,
            PAM_AUTH_ERR | PAM_USER_UNKNOWN | PAM_MAXTRIES | PAM_PERM_DENIED
                if step == Step::Authenticate =>
            {
                Kind::Rejected
            }
            _ => Kind::Unavailable,
        };
        Err(Self { kind, code })
    }

    /// A failure of the system that did not come from a code of PAM (a name it gave that is not
    /// a name, an item that is not there). `code` is the one to log.
    pub(crate) fn unavailable(code: i32) -> Self {
        Self {
            kind: Kind::Unavailable,
            code,
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The code PAM returned, for the journal and nowhere else.
    pub fn code(&self) -> i32 {
        self.code
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            Kind::Rejected => "login rejected",
            Kind::Unavailable => "the login service is not available",
            Kind::Aborted => "the login was aborted",
        })
    }
}

impl Error for Failure {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountKind {
    /// The password has expired and must be changed. Not done here: the user is told to change it
    /// on a console.
    MustChangePassword,
    Expired,
    Denied,
    Unavailable,
    Aborted,
}

/// A failure of the check of the account, which is made after the user is authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountFailure {
    kind: AccountKind,
    code: i32,
}

impl AccountFailure {
    pub fn check(code: i32) -> Result<(), Self> {
        let kind = match code {
            0 => return Ok(()),
            PAM_NEW_AUTHTOK_REQD => AccountKind::MustChangePassword,
            PAM_ACCT_EXPIRED => AccountKind::Expired,
            PAM_AUTH_ERR | PAM_PERM_DENIED | PAM_USER_UNKNOWN => AccountKind::Denied,
            PAM_ABORT => AccountKind::Aborted,
            _ => AccountKind::Unavailable,
        };
        Err(Self { kind, code })
    }

    pub fn kind(&self) -> AccountKind {
        self.kind
    }

    /// The code PAM returned, for the journal and nowhere else.
    pub fn code(&self) -> i32 {
        self.code
    }
}

impl fmt::Display for AccountFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            AccountKind::MustChangePassword => "the password must be changed",
            AccountKind::Expired => "the account has expired",
            AccountKind::Denied => "the account may not log in",
            AccountKind::Unavailable => "the login service is not available",
            AccountKind::Aborted => "the login was aborted",
        })
    }
}

impl Error for AccountFailure {}

#[cfg(test)]
mod tests;
