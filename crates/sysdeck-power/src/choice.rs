//! What the forms for the lid and idleness share: their rows, and how a key drives them.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::session_power::{Action, MAX_MINUTES};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use crate::{panel::PowerPanel, power::Command};

/// A form that ends in one command.
pub(crate) trait Choosing {
    fn form(&self) -> &OptionForm;
    fn form_mut(&mut self) -> &mut OptionForm;
    /// What the rows ask for, or the row that is wrong and why.
    fn command(&self) -> Result<Command, (usize, String)>;
    fn question(&self) -> String;
}

pub(crate) fn action_label(action: Action) -> String {
    match action {
        Action::Nothing => t!("s_nothing"),
        Action::Suspend => t!("s_suspend"),
        Action::Hibernate => t!("s_hibernate"),
        Action::PowerOff => t!("s_power_off"),
    }
    .into_owned()
}

/// The actions a row offers: what the machine can do, and what is already chosen. Doing
/// nothing is one of them only where `none` means something else.
pub(crate) fn offered(
    possible: &[Action],
    chosen: Option<Action>,
    with_nothing: bool,
) -> Vec<Action> {
    Action::ALL
        .into_iter()
        .filter(|a| {
            if *a == Action::Nothing {
                with_nothing
            } else {
                possible.contains(a) || chosen == Some(*a)
            }
        })
        .collect()
}

/// A row whose first choice, `none`, chooses no action.
pub(crate) fn action_row(
    label: String,
    none: String,
    offered: &[Action],
    chosen: Option<Action>,
) -> OptionRow {
    let at = chosen
        .and_then(|a| offered.iter().position(|o| *o == a))
        .map_or(0, |i| i + 1);
    let options = std::iter::once(none)
        .chain(offered.iter().map(|a| action_label(*a)))
        .collect();
    OptionRow::choice(label, options, at)
}

pub(crate) fn picked(form: &OptionForm, row: usize, offered: &[Action]) -> Option<Action> {
    offered.get(form.chosen(row).checked_sub(1)?).copied()
}

pub(crate) fn minutes_row(label: String, value: Option<u16>) -> OptionRow {
    OptionRow::text(
        label,
        value.map(|m| m.to_string()).unwrap_or_default(),
        |c| c.is_ascii_digit(),
        4,
        t!("s_never"),
    )
}

/// The minutes typed in a row; empty is never.
pub(crate) fn minutes(form: &OptionForm, row: usize) -> Result<Option<u16>, (usize, String)> {
    match form.typed(row) {
        "" => Ok(None),
        typed => typed
            .parse::<u16>()
            .ok()
            .filter(|m| (1..=MAX_MINUTES).contains(m))
            .map(Some)
            .ok_or_else(|| (row, t!("s_err_minutes", max = MAX_MINUTES).into_owned())),
    }
}

/// Empty dims just before the lock; 0 is never.
pub(crate) fn dim_row(label: String, value: Option<u16>) -> OptionRow {
    OptionRow::text(
        label,
        value.map(|m| m.to_string()).unwrap_or_default(),
        |c| c.is_ascii_digit(),
        4,
        t!("s_dim_default"),
    )
}

pub(crate) fn dim_minutes(form: &OptionForm, row: usize) -> Result<Option<u16>, (usize, String)> {
    match form.typed(row) {
        "" => Ok(None),
        typed => typed
            .parse::<u16>()
            .ok()
            .filter(|m| *m <= MAX_MINUTES)
            .map(Some)
            .ok_or_else(|| (row, t!("s_err_dim", max = MAX_MINUTES).into_owned())),
    }
}

impl PowerPanel {
    /// A key while one of these forms is open.
    pub(crate) fn type_in_session_form(&mut self, code: KeyCode) {
        let Some(open) = self.session.as_mut() else {
            return;
        };
        match open.form_mut().handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.session = None,
            OptionOutcome::Review => match open.command() {
                Ok(_) => {
                    let question = open.question();
                    open.form_mut().ask(question);
                }
                Err((row, why)) => open.form_mut().refuse(row, why),
            },
            OptionOutcome::Apply => {
                if let Some(Ok(command)) = self.session.take().map(|open| open.command()) {
                    self.finish_choosing(command);
                }
            }
        }
    }

    /// A declarative machine is not written to: the lines are offered instead.
    fn finish_choosing(&mut self, command: Command) {
        match command {
            Command::WriteLogind(dropin) if self.declarative => {
                self.proposed = Some(dropin);
                self.notice = Some(t!("l_declarative").into_owned());
            }
            command => self.send(command),
        }
    }
}
