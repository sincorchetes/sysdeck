//! Changing SELinux, through `sysdeck-selinuxd`. The panel only knows this trait, so the service
//! can be replaced by a fake in the tests.

use std::{future::Future, pin::Pin};

use rust_i18n::t;
use sysdeck_core::{
    daemon::{set_selinux_boolean, set_selinux_mode},
    grant,
};
use zbus::Connection;

pub type Answer<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

pub trait Switch: Send + Sync + 'static {
    /// Has SELinux enforce (or only log) until the next boot. `seen` is the mode the user was
    /// looking at, which the service checks again before it writes.
    fn set(&self, enforcing: bool, seen: bool) -> Answer<'_>;
    /// Turns a boolean of the policy on or off until the next boot; `seen` is the value the user
    /// was looking at.
    fn set_boolean<'a>(&'a self, name: &'a str, value: bool, seen: bool) -> Answer<'a>;
}

/// The service on the system bus. It is asked from a key press, so polkit may ask for the password.
pub struct Bus;

impl Switch for Bus {
    fn set(&self, enforcing: bool, seen: bool) -> Answer<'_> {
        Box::pin(async move {
            let connection = connect().await?;
            set_selinux_mode(&connection, enforcing, seen, true)
                .await
                .map_err(|e| said(&e))
        })
    }

    fn set_boolean<'a>(&'a self, name: &'a str, value: bool, seen: bool) -> Answer<'a> {
        Box::pin(async move {
            let connection = connect().await?;
            set_selinux_boolean(&connection, name, value, seen, true)
                .await
                .map_err(|e| said(&e))
        })
    }
}

async fn connect() -> Result<Connection, String> {
    Connection::system().await.map_err(|e| e.to_string())
}

/// What `sysdeck-selinuxd` answered, as a sentence: that it was not given the files of selinuxfs,
/// with the command that gives them, or its own words.
pub(crate) fn said(error: &zbus::Error) -> String {
    if grant::SELINUX.is_refusal(error) {
        return t!("not_granted", command = grant::SELINUX.command()).into_owned();
    }
    error.to_string()
}

#[cfg(test)]
mod tests {
    use sysdeck_core::grant;
    use zbus::fdo;

    use super::said;

    fn refusal(of: grant::Grant) -> zbus::Error {
        zbus::Error::from(of.refused())
    }

    #[test]
    fn a_service_that_was_not_given_its_files_is_said_with_the_command_in_both_languages() {
        let error = refusal(grant::SELINUX);
        assert_eq!(
            said(&error),
            "sysdeck-selinuxd has not been given the files of SELinux that it writes. As root, \
             run: sysdeck-grant enable selinuxd"
        );
        for locale in ["en-US", "es-ES"] {
            let command = grant::SELINUX.command();
            let sentence = rust_i18n::t!("not_granted", locale = locale, command = command);
            assert!(
                sentence.contains("sysdeck-grant enable selinuxd"),
                "{sentence}"
            );
            assert!(sentence.contains("root"), "{sentence}");
        }
        let spanish = rust_i18n::t!("not_granted", locale = "es-ES", command = "x");
        assert!(
            spanish.starts_with("A sysdeck-selinuxd no se le han dado"),
            "{spanish}"
        );
    }

    #[test]
    fn any_other_answer_is_said_as_it_came() {
        let denied = zbus::Error::FDO(Box::new(fdo::Error::AccessDenied("not allowed".into())));
        assert!(said(&denied).contains("not allowed"));
        assert!(!said(&refusal(grant::GROUPS)).contains("sysdeck-grant enable selinuxd"));
    }
}
