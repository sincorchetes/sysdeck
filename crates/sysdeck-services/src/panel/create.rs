//! Making a service or a timer: a form for each, checked by `sysdeck_core::unit_file` before
//! anything is written. They are always for the user's own manager.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::unit_file::{Kind, NewUnit, Restart, ServiceSpec, SpecError, TimerSpec, When};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::ServicesPanel;
use crate::job::Command;

/// The form that is open.
pub enum Creating {
    Service(OptionForm),
    Timer(OptionForm),
}

impl Creating {
    pub fn form(&self) -> &OptionForm {
        match self {
            Creating::Service(f) | Creating::Timer(f) => f,
        }
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        match self {
            Creating::Service(f) | Creating::Timer(f) => f,
        }
    }
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@')
}

fn line_char(c: char) -> bool {
    !c.is_control()
}

fn time_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || " :*,./~+-".contains(c)
}

fn choices(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| t!(*k).into_owned()).collect()
}

const NAME: usize = 0;
const DESCRIPTION: usize = 1;
const COMMAND: usize = 2;
const KIND: usize = 3;
const RESTART: usize = 4;
const WORKING_DIR: usize = 5;
const START: usize = 6;

const TIMER_STARTS: usize = 1;
const TIMER_KIND: usize = 2;
const TIMER_TIME: usize = 3;
const TIMER_PERSISTENT: usize = 4;
const TIMER_START: usize = 5;

fn service_form() -> OptionForm {
    let rows = vec![
        OptionRow::text(t!("f_name"), "", name_char, 64, t!("f_required")),
        OptionRow::text(t!("f_description"), "", line_char, 200, t!("f_none")),
        OptionRow::text(t!("f_command"), "", line_char, 1024, t!("f_required")),
        OptionRow::choice(t!("f_type"), choices(&["type_simple", "type_oneshot"]), 0),
        OptionRow::choice(
            t!("f_restart"),
            choices(&["restart_no", "restart_on_failure", "restart_always"]),
            0,
        ),
        OptionRow::text(t!("f_working_dir"), "", line_char, 1024, t!("f_default")),
        OptionRow::toggle(t!("f_start_now"), true),
    ];
    OptionForm::new(t!("new_service_title"), rows)
}

fn timer_form() -> OptionForm {
    let rows = vec![
        OptionRow::text(t!("f_name"), "", name_char, 64, t!("f_required")),
        OptionRow::text(t!("f_starts"), "", name_char, 80, t!("f_same_name")),
        OptionRow::choice(
            t!("f_when"),
            choices(&["when_calendar", "when_boot", "when_every"]),
            0,
        ),
        OptionRow::text(t!("f_time"), "daily", time_char, 100, t!("f_required")),
        OptionRow::toggle(t!("f_persistent"), true),
        OptionRow::toggle(t!("f_start_now"), true),
    ];
    OptionForm::new(t!("new_timer_title"), rows)
}

impl ServicesPanel {
    pub(super) fn new_service(&mut self) {
        self.creating = Some(Creating::Service(service_form()));
    }

    pub(super) fn new_timer(&mut self) {
        self.creating = Some(Creating::Timer(timer_form()));
    }

    /// A key while a form is open.
    pub(super) fn type_in_form(&mut self, code: KeyCode) {
        let Some(creating) = self.creating.as_mut() else {
            return;
        };
        match creating.form_mut().handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.creating = None,
            OptionOutcome::Review => self.review(),
            OptionOutcome::Apply => self.apply_form(),
        }
    }

    fn review(&mut self) {
        let Some(creating) = self.creating.as_mut() else {
            return;
        };
        let (unit, _) = build(creating);
        match unit.check() {
            Ok(()) => {
                let question = t!("create_question", file = unit.file_name());
                creating.form_mut().ask(question);
            }
            Err(error) => {
                let row = row_of(creating, &error);
                creating.form_mut().refuse(row, error.to_string());
            }
        }
    }

    fn apply_form(&mut self) {
        let Some(creating) = self.creating.take() else {
            return;
        };
        let (unit, start) = build(&creating);
        self.send(Command::Create { unit, start });
    }
}

/// The unit the form describes, and whether to enable and start it.
fn build(creating: &Creating) -> (NewUnit, bool) {
    let form = creating.form();
    match creating {
        Creating::Service(_) => {
            let spec = ServiceSpec {
                name: form.typed(NAME).trim().to_owned(),
                description: form.typed(DESCRIPTION).trim().to_owned(),
                command: form.typed(COMMAND).trim().to_owned(),
                kind: [Kind::Simple, Kind::Oneshot][form.chosen(KIND).min(1)],
                restart: [Restart::No, Restart::OnFailure, Restart::Always]
                    [form.chosen(RESTART).min(2)],
                working_dir: form.typed(WORKING_DIR).trim().to_owned(),
            };
            (NewUnit::Service(spec), form.toggled(START))
        }
        Creating::Timer(_) => {
            let time = form.typed(TIMER_TIME).trim().to_owned();
            let when = match form.chosen(TIMER_KIND) {
                0 => When::Calendar(time),
                1 => When::AfterBoot(time),
                _ => When::Every(time),
            };
            let starts = form.typed(TIMER_STARTS).trim();
            let spec = TimerSpec {
                name: form.typed(NAME).trim().to_owned(),
                activates: if starts.is_empty() || starts.ends_with(".service") {
                    starts.to_owned()
                } else {
                    format!("{starts}.service")
                },
                when,
                persistent: form.toggled(TIMER_PERSISTENT),
            };
            (NewUnit::Timer(spec), form.toggled(TIMER_START))
        }
    }
}

/// The row a mistake is in, to say it there.
fn row_of(creating: &Creating, error: &SpecError) -> usize {
    match (creating, error) {
        (_, SpecError::Name) => NAME,
        (_, SpecError::Description) => DESCRIPTION,
        (_, SpecError::Command) => COMMAND,
        (_, SpecError::WorkingDir) => WORKING_DIR,
        (_, SpecError::Activates) => TIMER_STARTS,
        (_, SpecError::When) => TIMER_TIME,
    }
}
