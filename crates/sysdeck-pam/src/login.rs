//! A login as a value whose type says how far it has got, so a call out of order does not compile.
//!
//! ```text
//! start ─▶ Login<Fresh> ─ authenticate ─▶ Login<Authenticated> ─ check_account ─▶ Login<Authorized>
//!                                                                  ─ open_session ─▶ OpenSession
//! ```
//!
//! Every step takes the login **by value**: it gives back the next one, or an error and the login
//! is gone, closed. A failed attempt is never retried on the same handle (what a module
//! remembered would live on); the manager starts a new login for the next try.
//!
//! What cannot be done is shown by the compiler. A session cannot be opened before the user is
//! authenticated, and nothing can be done with a login after a step has consumed it:
//!
//! ```compile_fail
//! use sysdeck_pam::{Fresh, Login};
//!
//! fn out_of_order(login: Login<Fresh>) {
//!     // `open_session` exists only on an authorized login.
//!     let _ = login.open_session();
//! }
//! ```
//!
//! ```compile_fail
//! use sysdeck_pam::{Fresh, Login};
//!
//! fn used_twice(login: Login<Fresh>) {
//!     let _first = login.authenticate();
//!     // The first call took the login.
//!     let _second = login.authenticate();
//! }
//! ```

use std::marker::PhantomData;

use crate::{
    AccountFailure, Conversation, EnvName, EnvValue, Failure, Service, Step, TtyName, UserName,
    raw::Raw, session::OpenSession,
};

/// Started: nothing has been asked of PAM yet.
pub struct Fresh;
/// The user proved who they are.
pub struct Authenticated;
/// And their account may log in.
pub struct Authorized;

mod sealed {
    /// The states in which the user is known.
    pub trait UserKnown {}
    impl UserKnown for super::Authenticated {}
    impl UserKnown for super::Authorized {}
}

pub struct Login<State> {
    raw: Raw,
    state: PhantomData<State>,
}

/// Starts a login of `user` for the PAM service `service`. PAM's questions go to `conversation`.
pub fn start(
    service: &Service,
    user: &UserName,
    conversation: Box<dyn Conversation>,
) -> Result<Login<Fresh>, Failure> {
    Raw::start(service, user, conversation).map(Login::from_raw)
}

impl<State> Login<State> {
    fn from_raw(raw: Raw) -> Self {
        Self {
            raw,
            state: PhantomData,
        }
    }

    /// The same login, one step on.
    fn advance<Next>(self) -> Login<Next> {
        Login::from_raw(self.raw)
    }
}

impl Login<Fresh> {
    /// Asks PAM to authenticate the user. PAM asks its questions through the conversation.
    pub fn authenticate(mut self) -> Result<Login<Authenticated>, Failure> {
        let code = self.raw.authenticate();
        Failure::check(Step::Authenticate, code)?;
        Ok(self.advance())
    }
}

impl Login<Authenticated> {
    /// Checks that the account may log in now: not expired, not locked, not out of hours.
    pub fn check_account(mut self) -> Result<Login<Authorized>, AccountFailure> {
        let code = self.raw.check_account();
        AccountFailure::check(code)?;
        Ok(self.advance())
    }
}

impl<State: sealed::UserKnown> Login<State> {
    /// The user PAM says is logging in. A module may have changed it from the one typed, so this
    /// is the one to look up and to start the session for.
    pub fn user(&self) -> Result<UserName, Failure> {
        self.raw.user()
    }
}

impl Login<Authorized> {
    /// Gives PAM a variable of the environment of the session, which modules read: `pam_systemd`
    /// takes the seat, the VT, the type and the class of the session from here. What may be set
    /// is the manager's decision, and nothing that the greeter sends goes through here.
    pub fn set_env(&mut self, name: &EnvName, value: &EnvValue) -> Result<(), Failure> {
        let code = self.raw.set_env(name, value);
        Failure::check(Step::Session, code)
    }

    /// Tells PAM the terminal of the login (`PAM_TTY`), which `pam_systemd` and the audit read.
    pub fn set_tty(&mut self, tty: &TtyName) -> Result<(), Failure> {
        let code = self.raw.set_tty(tty);
        Failure::check(Step::Session, code)
    }

    /// Establishes the credentials, opens the session, and establishes them again once it is open
    /// (the order of `login` and OpenSSH, because modules differ on when they expect it). If a step
    /// fails what was done before is undone as the login is dropped.
    ///
    /// The session lives as long as the returned value: the process that holds it is the one
    /// `pam_systemd` registers as its leader, so it has to outlive the session.
    pub fn open_session(mut self) -> Result<OpenSession, Failure> {
        let steps: [fn(&mut Raw) -> i32; 3] = [
            Raw::establish_credentials,
            Raw::open_session,
            Raw::reinitialize_credentials,
        ];
        for step in steps {
            Failure::check(Step::Session, step(&mut self.raw))?;
        }
        Ok(OpenSession::new(self.raw))
    }
}

#[cfg(test)]
mod env_tests;
#[cfg(test)]
mod module_support;
#[cfg(test)]
mod module_tests;
#[cfg(test)]
mod tests;
