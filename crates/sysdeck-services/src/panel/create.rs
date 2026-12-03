//! Making a service or a timer: a form for each, checked by `sysdeck_core::unit_file` before
//! anything is written. They are always for the user's own manager.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::unit_file::{
    Kind, NewUnit, Restart, ServiceSpec, SpecError, Target, TimerSpec, When,
};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::ServicesPanel;
use crate::job::Command;
use crate::{
    check::{self, Field, Problem},
    files::UnitDir,
    model::Snapshot,
};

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
const TARGET: usize = 6;
const START: usize = 7;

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
        OptionRow::choice(
            t!("f_target"),
            choices(&["target_default", "target_graphical", "target_manual"]),
            0,
        ),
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
        let found = unit
            .check()
            .map_err(|e| (row_of(creating, &e), e.to_string()))
            .and_then(|()| look_around(self.snapshot.as_ref(), &unit));
        let Some(creating) = self.creating.as_mut() else {
            return;
        };
        match found {
            Ok(()) => {
                let question = t!("create_question", file = unit.file_name());
                creating.form_mut().ask(question);
            }
            Err((row, text)) => creating.form_mut().refuse(row, text),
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
                target: [Target::Default, Target::GraphicalSession, Target::Manual]
                    [form.chosen(TARGET).min(2)],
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
        (_, SpecError::Command | SpecError::CommandQuotes) => COMMAND,
        (_, SpecError::WorkingDir) => WORKING_DIR,
        (_, SpecError::Activates) => TIMER_STARTS,
        (_, SpecError::Calendar | SpecError::Span) => TIMER_TIME,
    }
}

/// What the disk and the services listed say about the unit, with the row a problem is in.
fn look_around(snapshot: Option<&Snapshot>, unit: &NewUnit) -> Result<(), (usize, String)> {
    let at = |p: Problem| {
        let row = match p.field {
            Field::Name => NAME,
            Field::Command => COMMAND,
            Field::WorkingDir => WORKING_DIR,
            Field::Starts => TIMER_STARTS,
        };
        (row, p.text)
    };
    let dir = UnitDir::of_user().map_err(|text| (NAME, text))?;
    check::host(unit, &dir).map_err(at)?;
    snapshot.map_or(Ok(()), |s| check::against(unit, s).map_err(at))
}
