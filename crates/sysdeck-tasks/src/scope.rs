//! Which processes the Tasks panel shows: those of the user, or every one of the machine.

use zbus::{Error, fdo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    /// The processes of the user running the program: no privilege needed.
    #[default]
    Own,
    /// Every process of the machine, which `sysdeckd` serves to whoever polkit allows.
    All,
}

/// What the panel asks the process job to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Show every process, letting polkit ask for a password: the user asked for it.
    ShowAll,
    ShowOwn,
}

/// Why every process could not be shown, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeNote {
    /// Polkit wants the user to authenticate, or the authorization lapsed.
    AuthenticationRequired,
    /// Polkit refused, or the password prompt was cancelled.
    Denied,
    /// `sysdeckd` is not installed or cannot be started.
    Unavailable,
    Failed(String),
}

/// The scope the job reads now and, when it fell back from `All`, why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeReport {
    pub scope: Scope,
    pub note: Option<ScopeNote>,
}

/// Sorts a D-Bus error into what the user can do about it.
pub fn note_of(error: &Error) -> ScopeNote {
    match error {
        Error::FDO(e) => match **e {
            fdo::Error::InteractiveAuthorizationRequired(_) => ScopeNote::AuthenticationRequired,
            fdo::Error::AccessDenied(_) => ScopeNote::Denied,
            fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => ScopeNote::Unavailable,
            _ => ScopeNote::Failed(error.to_string()),
        },
        _ => ScopeNote::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fdo_error(e: fdo::Error) -> Error {
        Error::FDO(Box::new(e))
    }

    #[test]
    fn the_own_processes_are_the_default() {
        assert_eq!(Scope::default(), Scope::Own);
    }

    #[test]
    fn needing_to_authenticate_is_told_apart_from_being_refused() {
        let ask = fdo::Error::InteractiveAuthorizationRequired("ask".into());
        assert_eq!(note_of(&fdo_error(ask)), ScopeNote::AuthenticationRequired);
        let no = fdo::Error::AccessDenied("no".into());
        assert_eq!(note_of(&fdo_error(no)), ScopeNote::Denied);
    }

    #[test]
    fn a_missing_service_means_sysdeckd_is_not_there() {
        for e in [
            fdo::Error::ServiceUnknown("x".into()),
            fdo::Error::NameHasNoOwner("x".into()),
        ] {
            assert_eq!(note_of(&fdo_error(e)), ScopeNote::Unavailable);
        }
    }

    #[test]
    fn anything_else_keeps_its_message() {
        let got = note_of(&fdo_error(fdo::Error::Failed("boom".into())));
        assert!(
            matches!(&got, ScopeNote::Failed(m) if m.contains("boom")),
            "{got:?}"
        );
        let got = note_of(&Error::Failure("odd".into()));
        assert!(
            matches!(&got, ScopeNote::Failed(m) if m.contains("odd")),
            "{got:?}"
        );
    }
}
