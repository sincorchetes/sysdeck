//! The line at the bottom that says how the last action went.

use rust_i18n::t;
use sysdeck_ipp::{JobId, PrinterName};

use crate::{
    backend::{Action, Failure},
    change::Change,
    work::Outcome,
};

/// What the last action said, and whether it went well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub good: bool,
}

fn notice(text: std::borrow::Cow<'_, str>, good: bool) -> Notice {
    Notice {
        text: text.into_owned(),
        good,
    }
}

/// The key was pressed for a job the action does not fit (a finished job cannot be held).
pub fn not_possible() -> Notice {
    notice(t!("not_possible"), false)
}

pub fn acted(action: Action, outcome: Outcome) -> Notice {
    match (outcome, action) {
        (Outcome::Done, Action::Cancel) => notice(t!("canceled"), true),
        (Outcome::Done, Action::Hold) => notice(t!("held"), true),
        (Outcome::Done, Action::Release) => notice(t!("released"), true),
        (Outcome::Changed, _) => notice(t!("changed"), false),
        (Outcome::Refused(failure), _) => failed(failure),
    }
}

/// How a change of a printer ended.
pub fn changed(change: Change, outcome: Outcome) -> Notice {
    let said = match (outcome, change) {
        (Outcome::Done, Change::Default) => t!("default_set"),
        (Outcome::Done, Change::Enable(true)) => t!("printer_resumed"),
        (Outcome::Done, Change::Enable(false)) => t!("printer_paused"),
        (Outcome::Done, Change::Accept(true)) => t!("printer_accepting"),
        (Outcome::Done, Change::Accept(false)) => t!("printer_rejecting"),
        (Outcome::Done, Change::Remove) => t!("printer_removed"),
        (Outcome::Changed, _) => return notice(t!("printer_changed"), false),
        (Outcome::Refused(failure), _) => return failed(failure),
    };
    notice(said, true)
}

/// How a new queue was added.
pub fn added(outcome: Outcome) -> Notice {
    match outcome {
        Outcome::Done => notice(t!("printer_added"), true),
        Outcome::Changed => notice(t!("name_taken"), false),
        Outcome::Refused(failure) => failed(failure),
    }
}

/// The search of installed drivers found none.
pub fn no_driver() -> Notice {
    notice(t!("no_driver"), false)
}

/// The printer that was chosen cannot be turned into a form (LPD, or no usable address).
pub fn add_unavailable() -> Notice {
    notice(t!("add_unavailable"), false)
}

/// How the test page went: queued as a job, or why not.
pub fn printed(printer: &PrinterName, result: Result<JobId, Failure>) -> Notice {
    match result {
        Ok(id) => notice(t!("test_sent", printer = printer, id = id), true),
        Err(failure) => failed(failure),
    }
}

/// The printer does not take jobs, so a test page is not sent.
pub fn not_accepting() -> Notice {
    notice(t!("test_not_accepting"), false)
}

pub fn failed(failure: Failure) -> Notice {
    match failure {
        Failure::NeedsAuthorization => notice(t!("needs_authorization"), false),
        Failure::NotRunning => notice(t!("not_running"), false),
        Failure::NotInstalled => notice(t!("not_installed"), false),
        Failure::ServiceMissing => notice(t!("service_missing"), false),
        Failure::HelperMissing => notice(t!("helper_missing"), false),
        Failure::Gone | Failure::Other => notice(t!("failed"), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_outcome_has_its_own_words_and_only_a_done_one_is_good() {
        rust_i18n::set_locale("en-US");
        let done = acted(Action::Cancel, Outcome::Done);
        assert_eq!(done.text, "Job canceled");
        assert!(done.good);
        assert_eq!(acted(Action::Hold, Outcome::Done).text, "Job held");
        assert_eq!(acted(Action::Release, Outcome::Done).text, "Job released");
        let refusals = [
            (
                Outcome::Changed,
                "That job changed or is gone; nothing was done",
            ),
            (
                Outcome::Refused(Failure::NeedsAuthorization),
                "CUPS says this needs authorization",
            ),
            (Outcome::Refused(Failure::NotRunning), "CUPS is not running"),
            (
                Outcome::Refused(Failure::ServiceMissing),
                "The printing service is not running",
            ),
            (Outcome::Refused(Failure::Other), "That could not be done"),
            (Outcome::Refused(Failure::Gone), "That could not be done"),
        ];
        for (outcome, text) in refusals {
            let said = acted(Action::Cancel, outcome);
            assert_eq!(said.text, text);
            assert!(!said.good);
        }
        assert!(!not_possible().good);
        assert!(not_possible().text.contains("state"));
    }

    #[test]
    fn a_test_page_says_which_job_it_became_or_why_not() {
        rust_i18n::set_locale("en-US");
        let hp = PrinterName::new("hp").unwrap();
        let sent = printed(&hp, Ok(JobId::new(12).unwrap()));
        assert_eq!(sent.text, "Test page sent to hp (job 12)");
        assert!(sent.good);
        let refused = printed(&hp, Err(Failure::NeedsAuthorization));
        assert_eq!(refused.text, "CUPS says this needs authorization");
        assert!(!refused.good);
        assert_eq!(not_accepting().text, "That printer is not accepting jobs");
        assert!(!not_accepting().good);
    }
}
