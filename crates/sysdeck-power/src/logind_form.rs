//! The form behind `I`: what logind does with the lid and idleness when nobody is logged in.
//! `sysdeck-logindd` writes it; on a declarative machine the lines are only shown (`#`).

use std::{fs::File, io::Read};

use rust_i18n::t;
use sysdeck_core::{
    logind_dropin::{Dropin, FILE_PATH, MAX_BYTES},
    nix,
    session_power::Action,
};
use sysdeck_panel::OptionForm;

use crate::{
    choice::{Choosing, action_row, minutes, minutes_row, offered, picked},
    panel::PowerPanel,
    power::Command,
    session_form::Session,
};

/// What the form needs: what the drop-in says now, and the machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct System {
    pub written: Dropin,
    pub possible: Vec<Action>,
    pub laptop: bool,
}

impl System {
    /// What the drop-in says, with what is already known of the machine.
    pub async fn of(session: Session) -> Self {
        Self {
            written: tokio::task::spawn_blocking(written)
                .await
                .unwrap_or_default(),
            possible: session.possible,
            laptop: session.laptop,
        }
    }
}

/// The drop-in as it is; anyone may read it. One that is not there says nothing.
fn written() -> Dropin {
    let mut text = String::new();
    let read = File::open(FILE_PATH).and_then(|file| {
        if !file.metadata()?.is_file() {
            return Ok(0);
        }
        file.take(MAX_BYTES).read_to_string(&mut text)
    });
    read.map_or_else(|_| Dropin::default(), |_| Dropin::parse(&text))
}

struct LogindForm {
    form: OptionForm,
    /// What is kept of what the form does not show.
    written: Dropin,
    laptop: bool,
    lid: Vec<Action>,
    lid_on_mains: Vec<Action>,
    idle: Vec<Action>,
}

impl LogindForm {
    fn new(system: System) -> Self {
        let System {
            written,
            possible,
            laptop,
        } = system;
        let lid = offered(&possible, written.lid, true);
        let lid_on_mains = offered(&possible, written.lid_on_mains, true);
        let idle = offered(&possible, written.idle.map(|(a, _)| a), false);
        let mut rows = Vec::new();
        if laptop {
            let none = t!("s_system").into_owned();
            rows.push(action_row(
                t!("l_lid").into_owned(),
                none.clone(),
                &lid,
                written.lid,
            ));
            rows.push(action_row(
                t!("l_lid_mains").into_owned(),
                none,
                &lid_on_mains,
                written.lid_on_mains,
            ));
        }
        rows.push(action_row(
            t!("s_idle").into_owned(),
            t!("s_system").into_owned(),
            &idle,
            written.idle.map(|(a, _)| a),
        ));
        rows.push(minutes_row(
            t!("s_idle_minutes").into_owned(),
            written.idle.map(|(_, m)| m),
        ));
        Self {
            form: OptionForm::new(t!("l_title"), rows),
            written,
            laptop,
            lid,
            lid_on_mains,
            idle,
        }
    }

    fn read(&self) -> Result<Dropin, (usize, String)> {
        let mut dropin = self.written;
        // The idle rows come after the two of the lid, when there are any.
        let first = if self.laptop { 2 } else { 0 };
        if self.laptop {
            dropin.lid = picked(&self.form, 0, &self.lid);
            dropin.lid_on_mains = picked(&self.form, 1, &self.lid_on_mains);
        }
        let action = picked(&self.form, first, &self.idle);
        let after = minutes(&self.form, first + 1)?;
        dropin.idle = match (action, after) {
            (Some(action), Some(after)) => Some((action, after)),
            (Some(_), None) => return Err((first + 1, t!("s_err_after").into_owned())),
            (None, _) => None,
        };
        Ok(dropin)
    }
}

impl Choosing for LogindForm {
    fn form(&self) -> &OptionForm {
        &self.form
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        &mut self.form
    }

    fn command(&self) -> Result<Command, (usize, String)> {
        self.read().map(Command::WriteLogind)
    }

    fn question(&self) -> String {
        t!("l_question").into_owned()
    }
}

/// The lines of a NixOS configuration that say the same.
pub(crate) fn nixos(dropin: &Dropin) -> String {
    let mut config = nix::Config::default();
    config.comment("What logind does with the lid and idleness with nobody logged in");
    for (key, value) in dropin.settings() {
        config.set(
            &format!("services.logind.settings.Login.{key}"),
            nix::Value::Text(value),
        );
    }
    config.render()
}

impl PowerPanel {
    pub(crate) fn open_logind_form(&mut self, system: System) {
        self.session = Some(Box::new(LogindForm::new(system)));
    }
}

#[cfg(test)]
mod tests;
