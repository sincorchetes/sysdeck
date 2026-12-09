//! The form behind `i`: what to do with the lid, when nobody is there and on a low battery.
//!
//! It only writes the user's own configuration; `sysdeck-sessiond` is what acts on it. The
//! file is read when the form is asked for, so what was written by hand is not undone.

use std::path::PathBuf;

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::{
    config::Store,
    power_profile::{Machine, sysfs},
    session_power::{Action, Choices, MAX_MINUTES, SessionPower, Supply},
};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};
use zbus::{Connection, Proxy};

use crate::{panel::PowerPanel, power::Command};

/// What the form needs before it can open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    pub chosen: SessionPower,
    /// The actions logind says this machine can do without asking anyone.
    pub possible: Vec<Action>,
    /// Told from `/sys`, so it does not depend on any service answering.
    pub laptop: bool,
}

/// One row of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Lid(Supply),
    Lock(Supply),
    Idle(Supply),
    IdleMinutes(Supply),
    LowBattery,
}

/// A desktop has no lid and no battery to choose for.
fn fields(laptop: bool) -> Vec<Field> {
    let idle = |s| [Field::Lock(s), Field::Idle(s), Field::IdleMinutes(s)];
    if !laptop {
        return idle(Supply::Mains).to_vec();
    }
    [Supply::Mains, Supply::Battery]
        .into_iter()
        .flat_map(|s| [Field::Lid(s)].into_iter().chain(idle(s)))
        .chain([Field::LowBattery])
        .collect()
}

pub struct SessionForm {
    form: OptionForm,
    fields: Vec<Field>,
    /// What the file said, so that what the form does not show is kept.
    chosen: SessionPower,
    /// The actions offered in each row that chooses one; the first choice is always "none".
    offered: Vec<Vec<Action>>,
}

fn action_label(action: Action) -> String {
    match action {
        Action::Nothing => t!("s_nothing"),
        Action::Suspend => t!("s_suspend"),
        Action::Hibernate => t!("s_hibernate"),
        Action::PowerOff => t!("s_power_off"),
    }
    .into_owned()
}

fn label(field: Field, laptop: bool) -> String {
    let (name, supply) = match field {
        Field::Lid(s) => (t!("s_lid"), s),
        Field::Lock(s) => (t!("s_lock"), s),
        Field::Idle(s) => (t!("s_idle"), s),
        Field::IdleMinutes(s) => (t!("s_idle_minutes"), s),
        Field::LowBattery => return t!("s_low_battery").into_owned(),
    };
    match supply {
        _ if !laptop => name.into_owned(),
        Supply::Mains => format!("{} · {name}", t!("on_ac")),
        Supply::Battery => format!("{} · {name}", t!("on_battery")),
    }
}

fn chosen_action(power: &SessionPower, field: Field) -> Option<Action> {
    let key = match field {
        Field::Lid(s) => &power.on(s).lid,
        Field::Idle(s) => &power.on(s).idle,
        Field::LowBattery => &power.low_battery,
        Field::Lock(_) | Field::IdleMinutes(_) => return None,
    };
    key.as_deref().and_then(Action::from_key)
}

/// The actions a row offers: what the machine can do, and what is already chosen.
fn offers(field: Field, session: &Session) -> Vec<Action> {
    let chosen = chosen_action(&session.chosen, field);
    Action::ALL
        .into_iter()
        .filter(|a| {
            // Doing nothing is a choice only for the lid: elsewhere it is the "none" row.
            if *a == Action::Nothing {
                matches!(field, Field::Lid(_))
            } else {
                session.possible.contains(a) || chosen == Some(*a)
            }
        })
        .collect()
}

fn row(field: Field, laptop: bool, session: &Session, offered: &[Action]) -> OptionRow {
    let label = label(field, laptop);
    let minutes = |value: Option<u16>| {
        OptionRow::text(
            label.clone(),
            value.map(|m| m.to_string()).unwrap_or_default(),
            |c| c.is_ascii_digit(),
            4,
            t!("s_never"),
        )
    };
    match field {
        Field::Lock(s) => minutes(session.chosen.on(s).lock_minutes),
        Field::IdleMinutes(s) => minutes(session.chosen.on(s).idle_minutes),
        Field::Lid(_) | Field::Idle(_) | Field::LowBattery => {
            let none = match field {
                Field::Lid(_) => t!("s_system"),
                _ => t!("s_nothing"),
            };
            let at = chosen_action(&session.chosen, field)
                .and_then(|a| offered.iter().position(|o| *o == a))
                .map_or(0, |i| i + 1);
            let options = std::iter::once(none.into_owned())
                .chain(offered.iter().map(|a| action_label(*a)))
                .collect();
            OptionRow::choice(label, options, at)
        }
    }
}

impl SessionForm {
    fn new(session: Session, laptop: bool) -> Self {
        let fields = fields(laptop);
        let offered: Vec<_> = fields.iter().map(|f| offers(*f, &session)).collect();
        let rows = fields
            .iter()
            .zip(&offered)
            .map(|(field, offered)| row(*field, laptop, &session, offered))
            .collect();
        Self {
            form: OptionForm::new(t!("s_title"), rows),
            fields,
            chosen: session.chosen,
            offered,
        }
    }

    /// What the rows say, or the row that is wrong and why.
    fn read(&self) -> Result<SessionPower, (usize, String)> {
        let mut power = self.chosen.clone();
        for (at, field) in self.fields.iter().enumerate() {
            let action = || {
                let chosen = self.form.chosen(at).checked_sub(1)?;
                self.offered[at].get(chosen).map(|a| a.key().to_owned())
            };
            let minutes = || match self.form.typed(at) {
                "" => Ok(None),
                typed => typed
                    .parse::<u16>()
                    .ok()
                    .filter(|m| (1..=MAX_MINUTES).contains(m))
                    .map(Some)
                    .ok_or_else(|| (at, t!("s_err_minutes", max = MAX_MINUTES).into_owned())),
            };
            match *field {
                Field::Lid(s) => of(&mut power, s).lid = action(),
                Field::Idle(s) => of(&mut power, s).idle = action(),
                Field::LowBattery => power.low_battery = action(),
                Field::Lock(s) => of(&mut power, s).lock_minutes = minutes()?,
                Field::IdleMinutes(s) => {
                    let after = minutes()?;
                    if after.is_none() && of(&mut power, s).idle.is_some() {
                        return Err((at, t!("s_err_after").into_owned()));
                    }
                    of(&mut power, s).idle_minutes = after;
                }
            }
        }
        Ok(power)
    }

    pub(crate) fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        self.form.draw(frame, area);
    }
}

fn of(power: &mut SessionPower, supply: Supply) -> &mut Choices {
    match supply {
        Supply::Mains => &mut power.mains,
        Supply::Battery => &mut power.battery,
    }
}

/// Reads what is chosen and what the machine can do.
pub async fn load(system: &Connection, sys: PathBuf) -> Session {
    let (chosen, laptop) = tokio::task::spawn_blocking(move || {
        let laptop = sysfs::supply(&sys).machine == Machine::Laptop;
        let chosen =
            Store::of_user().map_or_else(SessionPower::default, |s| s.load().config.session_power);
        (chosen, laptop)
    })
    .await
    .unwrap_or_default();
    Session {
        chosen,
        possible: possible(system).await,
        laptop,
    }
}

async fn possible(system: &Connection) -> Vec<Action> {
    let Ok(logind) = Proxy::new(
        system,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await
    else {
        return vec![];
    };
    let mut possible = vec![];
    for (method, action) in [
        ("CanSuspend", Action::Suspend),
        ("CanHibernate", Action::Hibernate),
        ("CanPowerOff", Action::PowerOff),
    ] {
        let answer: zbus::Result<String> = logind.call(method, &()).await;
        if answer.is_ok_and(|a| a == "yes") {
            possible.push(action);
        }
    }
    possible
}

/// The blocking part: writes the choices to the user's configuration.
pub fn save(chosen: SessionPower) -> Result<(), String> {
    let store = Store::of_user().ok_or_else(|| "no configuration folder".to_owned())?;
    store
        .update(|config| config.session_power = chosen)
        .map_err(|e| e.to_string())
}

impl PowerPanel {
    /// The job read what the form needs: it opens.
    pub(crate) fn open_session_form(&mut self, session: Session) {
        let laptop = session.laptop;
        self.session = Some(SessionForm::new(session, laptop));
    }

    /// A key while the form is open.
    pub(crate) fn type_in_session_form(&mut self, code: KeyCode) {
        let Some(open) = self.session.as_mut() else {
            return;
        };
        match open.form.handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.session = None,
            OptionOutcome::Review => match open.read() {
                Ok(_) => open.form.ask(t!("s_question")),
                Err((row, why)) => open.form.refuse(row, why),
            },
            OptionOutcome::Apply => {
                if let Some(Ok(chosen)) = self.session.take().map(|open| open.read()) {
                    self.send(Command::SaveSession(chosen));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
