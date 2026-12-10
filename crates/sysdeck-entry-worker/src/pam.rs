//! What the worker needs from PAM, as a trait so that the conversation is tested without
//! `libpam`. The order of the calls to PAM is not the trait's to keep: the types of
//! `sysdeck-pam` already do.

use sysdeck_entry::protocol::{Event, Reason};
use sysdeck_pam::{
    AccountFailure, AccountKind, Authorized, Conversation, Failure, Kind, Login, Service, UserName,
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
