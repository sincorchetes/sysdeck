//! An open PAM session. While this value lives the session is open; closing it, or dropping it,
//! closes the session, deletes the credentials and ends the PAM transaction.

use crate::{EnvVar, Failure, Step, UserName, raw::Raw};

pub struct OpenSession {
    raw: Raw,
}

impl OpenSession {
    pub(crate) fn new(raw: Raw) -> Self {
        Self { raw }
    }

    /// The user the session is for, as PAM says it.
    pub fn user(&self) -> Result<UserName, Failure> {
        self.raw.user()
    }

    /// The environment PAM built for the session, with what modules added: bounded, and only the
    /// entries that are `NAME=value` with a plain name. What PAM handed over is wiped and freed.
    pub fn env(&self) -> Result<Vec<EnvVar>, Failure> {
        self.raw.env()
    }

    /// Closes the session and deletes the credentials, and tells how it went. Both are tried even
    /// if the first fails, and the first failure is the one given. Dropping does the same without
    /// telling: there is nobody to tell.
    pub fn close(mut self) -> Result<(), Failure> {
        let closed = self.raw.close_session();
        let deleted = self.raw.delete_credentials();
        Failure::check(Step::Session, closed)?;
        Failure::check(Step::Session, deleted)
    }
}
