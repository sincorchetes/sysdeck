//! What the worker needs from PAM, as a trait so that the conversation is tested without
//! `libpam`. The order of the calls to PAM is not the trait's to keep: the types of
//! `sysdeck-pam` already do.

use sysdeck_entry::protocol::{Event, Reason};
use sysdeck_pam::{
    AccountFailure, AccountKind, Authorized, Conversation, EnvName, EnvValue, EnvVar, Failure,
    Kind, Login, OpenSession, Service, TtyName, UserName,
};

/// Why PAM did not let the user in, with the code for the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Authentication(Failure),
    Account(AccountFailure),
}

impl Refusal {
    /// What the greeter is told. A wrong password and an unknown user are one and the same.
    pub(crate) fn event(self) -> Event {
        let reason = match self {
            Self::Authentication(failure) => match failure.kind() {
                Kind::Rejected => return Event::Rejected,
                Kind::Unavailable | Kind::Aborted => Reason::Unavailable,
            },
            Self::Account(failure) => match failure.kind() {
                AccountKind::MustChangePassword => Reason::MustChangePassword,
                AccountKind::Expired => Reason::AccountExpired,
                AccountKind::Denied => Reason::AccountDenied,
                AccountKind::Unavailable | AccountKind::Aborted => Reason::Unavailable,
            },
        };
        Event::Failed(reason)
    }

    /// Whether PAM asked for the login to end now: no further attempt is taken.
    pub(crate) fn aborts(self) -> bool {
        match self {
            Self::Authentication(failure) => failure.kind() == Kind::Aborted,
            Self::Account(failure) => failure.kind() == AccountKind::Aborted,
        }
    }
}

pub trait Pam {
    /// A user who is in and may log in: what the session is opened with.
    type Login;

    /// One attempt, on a transaction of its own: authentication and then the account. PAM's
    /// questions go to `conversation`.
    fn authorize(
        &mut self,
        user: &UserName,
        conversation: Box<dyn Conversation>,
    ) -> Result<Self::Login, Refusal>;
}

/// What is done with a user who is in, up to their session being open. Dropping it, at either
/// step, undoes what was done.
pub trait AuthorizedLogin {
    type Open: OpenLogin;

    /// The user PAM says is logging in, which may not be the one typed.
    fn user(&self) -> Result<UserName, Failure>;
    fn set_env(&mut self, name: &EnvName, value: &EnvValue) -> Result<(), Failure>;
    fn set_tty(&mut self, tty: &TtyName) -> Result<(), Failure>;
    fn open(self) -> Result<Self::Open, Failure>;
}

pub trait OpenLogin {
    /// The environment PAM built for the session.
    fn env(&self) -> Result<Vec<EnvVar>, Failure>;
    fn close(self) -> Result<(), Failure>;
}

impl AuthorizedLogin for Login<Authorized> {
    type Open = OpenSession;

    fn user(&self) -> Result<UserName, Failure> {
        Login::user(self)
    }

    fn set_env(&mut self, name: &EnvName, value: &EnvValue) -> Result<(), Failure> {
        Login::set_env(self, name, value)
    }

    fn set_tty(&mut self, tty: &TtyName) -> Result<(), Failure> {
        Login::set_tty(self, tty)
    }

    fn open(self) -> Result<OpenSession, Failure> {
        self.open_session()
    }
}

impl OpenLogin for OpenSession {
    fn env(&self) -> Result<Vec<EnvVar>, Failure> {
        OpenSession::env(self)
    }

    fn close(self) -> Result<(), Failure> {
        OpenSession::close(self)
    }
}

/// The PAM of the system, with the service of the manager.
pub struct SystemPam {
    service: Service,
}

impl SystemPam {
    pub fn new(service: Service) -> Self {
        Self { service }
    }
}

impl Pam for SystemPam {
    type Login = Login<Authorized>;

    fn authorize(
        &mut self,
        user: &UserName,
        conversation: Box<dyn Conversation>,
    ) -> Result<Self::Login, Refusal> {
        sysdeck_pam::start(&self.service, user, conversation)
            .and_then(Login::authenticate)
            .map_err(Refusal::Authentication)?
            .check_account()
            .map_err(Refusal::Account)
    }
}
