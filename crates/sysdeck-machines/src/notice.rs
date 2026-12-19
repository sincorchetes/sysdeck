//! The line under the panel that says how the last action ended.

use crate::draw::problem;
use rust_i18n::t;
use sysdeck_libvirt::{Action, HvError};
use sysdeck_machine_spec::Connection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Good,
    /// It worked, and the user should know what it means.
    Warn,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub level: Level,
    pub text: String,
}

/// An action that does not make sense for the machine as the list shows it: nothing was asked.
pub fn not_possible() -> Notice {
    Notice {
        level: Level::Bad,
        text: t!("stale_not_allowed").into_owned(),
    }
}

/// The connection that is shown has no serial console (libvirt-dbus has none).
pub fn no_console_here() -> Notice {
    Notice {
        level: Level::Bad,
        text: t!("view_unsupported").into_owned(),
    }
}

/// A machine that is not running has no console yet.
pub fn not_running() -> Notice {
    Notice {
        level: Level::Bad,
        text: t!("console_not_running").into_owned(),
    }
}

/// Why the console could not be opened: what a failed read says, and for a refusal of polkit that
/// a rule for `domain:open_device` is what is missing.
pub fn console_failed(error: &HvError, connection: Connection) -> Notice {
    let text = match error {
        HvError::Denied => t!("denied_console").into_owned(),
        other => failure(other, connection),
    };
    Notice {
        level: Level::Bad,
        text,
    }
}

/// How an action ended.
pub fn ended(action: Action, outcome: &Result<(), HvError>, connection: Connection) -> Notice {
    match outcome {
        Ok(()) => done(action),
        Err(error) => Notice {
            level: Level::Bad,
            text: failure(error, connection),
        },
    }
}

fn done(action: Action) -> Notice {
    let key = format!("done_{}", action.key());
    // The machine will start by itself at every boot of the computer: said, not only done.
    let level = if action == Action::Autostart(true) {
        Level::Warn
    } else {
        Level::Good
    };
    Notice {
        level,
        text: t!(key.as_str()).into_owned(),
    }
}

fn failure(error: &HvError, connection: Connection) -> String {
    match error {
        HvError::Stale(stale) => t!(stale.key()).into_owned(),
        HvError::Denied => match connection {
            Connection::Session => t!("denied_action"),
            Connection::System => t!("denied_action_system"),
        }
        .into_owned(),
        HvError::TimedOut => t!("action_timed_out").into_owned(),
        other => problem(other, connection),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sysdeck_libvirt::Stale;

    const SESSION: Connection = Connection::Session;

    #[test]
    fn a_done_action_says_so_and_autostart_warns() {
        rust_i18n::set_locale("en-US");
        let started = ended(Action::Start, &Ok(()), SESSION);
        assert_eq!(started.level, Level::Good);
        assert_eq!(started.text, "Machine started");
        let on = ended(Action::Autostart(true), &Ok(()), SESSION);
        assert_eq!(on.level, Level::Warn);
        assert!(on.text.contains("every boot"), "{}", on.text);
        assert_eq!(
            ended(Action::Autostart(false), &Ok(()), SESSION).level,
            Level::Good
        );
    }

    #[test]
    fn a_stale_pin_says_what_changed_and_other_errors_say_what_libvirt_said() {
        rust_i18n::set_locale("en-US");
        let state = ended(Action::Start, &Err(HvError::Stale(Stale::State)), SESSION);
        assert_eq!(state.level, Level::Bad);
        assert!(state.text.contains("another state"), "{}", state.text);
        let xml = ended(Action::Start, &Err(HvError::Stale(Stale::Xml)), SESSION);
        assert!(xml.text.contains("changed"), "{}", xml.text);
        let gone = ended(Action::Start, &Err(HvError::NotFound), SESSION);
        assert!(gone.text.contains("does not exist"), "{}", gone.text);
        let failed = ended(Action::Start, &Err(HvError::failed("no disk")), SESSION);
        assert!(failed.text.contains("no disk"), "{}", failed.text);
        assert!(not_possible().text.contains("not possible"));
    }

    #[test]
    fn an_action_that_timed_out_says_it_may_have_happened_and_is_not_a_reading_problem() {
        rust_i18n::set_locale("en-US");
        let slow = ended(Action::Start, &Err(HvError::TimedOut), SESSION);
        assert_eq!(slow.level, Level::Bad);
        assert!(
            slow.text.contains("may or may not have changed"),
            "{}",
            slow.text
        );
        assert!(!slow.text.contains("Wait a moment"), "{}", slow.text);
    }

    #[test]
    fn a_refusal_of_polkit_on_the_system_connection_says_a_rule_is_needed() {
        rust_i18n::set_locale("en-US");
        let system = ended(Action::Start, &Err(HvError::Denied), Connection::System);
        assert!(system.text.contains("needs a rule"), "{}", system.text);
        assert!(system.text.contains("nothing was done"), "{}", system.text);
        let session = ended(Action::Start, &Err(HvError::Denied), Connection::Session);
        assert!(!session.text.contains("polkit"), "{}", session.text);
    }
}
