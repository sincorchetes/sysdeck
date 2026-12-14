//! A sysdeck that runs inside the Terminal panel of another one (`sysdeck_core::nesting`). Its own
//! Terminal panel would start a shell in which sysdeck can be started again, without end, each
//! level with its tabs, panes and shells, so a nested sysdeck has no Terminal panel and
//! `sysdeck --terminal` does not start in it.

use rust_i18n::t;

use crate::startup::Startup;

const TERMINAL: &str = "terminal";

/// Takes the Terminal panel out of the list of this run. It is only in memory: what is written to
/// `config.toml` is read again and changed by one thing at a time, so the file of the user does
/// not keep a module off that was only off here.
pub fn leave_out_the_terminal(startup: &mut Startup) {
    if !startup.config.disabled.iter().any(|id| id == TERMINAL) {
        startup.config.disabled.push(TERMINAL.to_owned());
    }
}

/// What `sysdeck --terminal` says when it is started inside a Terminal panel.
pub fn refusal() -> String {
    t!("nested_refusal").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_panel_is_left_out_once_and_what_was_off_stays_off() {
        let mut startup = Startup::without_file();
        startup.config.disabled.push("sensors".to_owned());
        leave_out_the_terminal(&mut startup);
        leave_out_the_terminal(&mut startup);
        assert_eq!(startup.config.disabled, ["sensors", TERMINAL]);
        assert!(!startup.config.is_enabled(TERMINAL));
        assert!(startup.config.is_enabled("tasks"));
    }

    #[test]
    fn a_terminal_that_was_off_already_is_not_added_again() {
        let mut startup = Startup::without_file();
        startup.config.disabled.push(TERMINAL.to_owned());
        leave_out_the_terminal(&mut startup);
        assert_eq!(startup.config.disabled, [TERMINAL]);
    }

    #[test]
    fn the_refusal_says_why_in_the_language_of_the_user() {
        rust_i18n::set_locale("en-US");
        assert!(refusal().contains("another sysdeck"), "{}", refusal());
        rust_i18n::set_locale("es-ES");
        assert!(refusal().contains("otro sysdeck"), "{}", refusal());
        rust_i18n::set_locale("en-US");
    }
}
