//! The form behind `i`: what to do with the lid, when nobody is there and on a low battery.
//!
//! It only writes the user's own configuration; `sysdeck-sessiond` is what acts on it. The
//! file is read when the form is asked for, so what was written by hand is not undone.

use std::path::PathBuf;

use rust_i18n::t;
use sysdeck_core::{
    config::Store,
    power_profile::{Machine, sysfs},
    session_power::{Action, Choices, SessionPower, Supply},
};
use sysdeck_panel::{OptionForm, OptionRow};
use zbus::{Connection, Proxy};

use crate::{
    choice::{Choosing, action_row, dim_minutes, dim_row, minutes, minutes_row, offered, picked},
    panel::PowerPanel,
    power::Command,
};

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
    PowerButton(Supply),
    Dim(Supply),
    Lock(Supply),
    Idle(Supply),
    IdleMinutes(Supply),
    LowBattery,
}

/// A desktop has no lid and no battery to choose for.
fn fields(laptop: bool) -> Vec<Field> {
    let idle = |s| {
        [
            Field::Dim(s),
            Field::Lock(s),
            Field::Idle(s),
            Field::IdleMinutes(s),
            Field::PowerButton(s),
        ]
    };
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

fn label(field: Field, laptop: bool) -> String {
    let (name, supply) = match field {
        Field::Lid(s) => (t!("s_lid"), s),
        Field::PowerButton(s) => (t!("s_power_button"), s),
        Field::Dim(s) => (t!("s_dim"), s),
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
        Field::PowerButton(s) => &power.on(s).power_button,
        Field::Idle(s) => &power.on(s).idle,
        Field::LowBattery => &power.low_battery,
        Field::Dim(_) | Field::Lock(_) | Field::IdleMinutes(_) => return None,
    };
    key.as_deref().and_then(Action::from_key)
}

fn offers(field: Field, session: &Session) -> Vec<Action> {
    let chosen = chosen_action(&session.chosen, field);
    // Doing nothing is a choice only for the lid and the button: elsewhere it is the "none" row.
    let ignorable = matches!(field, Field::Lid(_) | Field::PowerButton(_));
    offered(&session.possible, chosen, ignorable)
}

fn row(field: Field, laptop: bool, session: &Session, offered: &[Action]) -> OptionRow {
    let label = label(field, laptop);
    match field {
        Field::Dim(s) => dim_row(label, session.chosen.on(s).dim_minutes),
        Field::Lock(s) => minutes_row(label, session.chosen.on(s).lock_minutes),
        Field::IdleMinutes(s) => minutes_row(label, session.chosen.on(s).idle_minutes),
        Field::Lid(_) | Field::PowerButton(_) | Field::Idle(_) | Field::LowBattery => {
            let none = match field {
                Field::Lid(_) | Field::PowerButton(_) => t!("s_system"),
                _ => t!("s_nothing"),
            };
            let chosen = chosen_action(&session.chosen, field);
            action_row(label, none.into_owned(), offered, chosen)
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
            let action = || picked(&self.form, at, &self.offered[at]).map(|a| a.key().to_owned());
            match *field {
                Field::Lid(s) => of(&mut power, s).lid = action(),
                Field::PowerButton(s) => of(&mut power, s).power_button = action(),
                Field::Idle(s) => of(&mut power, s).idle = action(),
                Field::LowBattery => power.low_battery = action(),
                Field::Dim(s) => of(&mut power, s).dim_minutes = dim_minutes(&self.form, at)?,
                Field::Lock(s) => of(&mut power, s).lock_minutes = minutes(&self.form, at)?,
                Field::IdleMinutes(s) => {
                    let after = minutes(&self.form, at)?;
                    if after.is_none() && of(&mut power, s).idle.is_some() {
                        return Err((at, t!("s_err_after").into_owned()));
                    }
                    of(&mut power, s).idle_minutes = after;
                }
            }
        }
        Ok(power)
    }
}

impl Choosing for SessionForm {
    fn form(&self) -> &OptionForm {
        &self.form
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        &mut self.form
    }

    fn command(&self) -> Result<Command, (usize, String)> {
        self.read().map(Command::SaveSession)
    }

    fn question(&self) -> String {
        t!("s_question").into_owned()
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
        .update(|config| config.session_power = chosen.clone())
        .map_err(|e| e.to_string())
}

impl PowerPanel {
    /// The job read what the form needs: it opens.
    pub(crate) fn open_session_form(&mut self, session: Session) {
        let laptop = session.laptop;
        self.session = Some(Box::new(SessionForm::new(session, laptop)));
    }
}

#[cfg(test)]
mod tests;
