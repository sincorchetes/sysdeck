//! Changing a row: the box that takes what is typed, and the checks that come before anything
//! is asked of systemd.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::system_settings as check;
use sysdeck_panel::{LineForm, LineOutcome};

use crate::{
    bus::Command,
    model::Snapshot,
    panel::{Row, SystemPanel},
};

/// The box that is open, and the row it is for.
pub struct Editing {
    pub(crate) row: Row,
    pub(crate) form: LineForm,
}

impl Row {
    pub fn label(self) -> String {
        match self {
            Row::Hostname => t!("row_hostname"),
            Row::Pretty => t!("row_pretty"),
            Row::Zone => t!("row_zone"),
            Row::Ntp => t!("row_ntp"),
            Row::Language => t!("row_language"),
            Row::Keymap => t!("row_keymap"),
        }
        .into_owned()
    }

    fn question(self) -> String {
        match self {
            Row::Hostname => t!("ask_hostname"),
            Row::Pretty => t!("ask_pretty"),
            Row::Zone => t!("ask_zone"),
            Row::Language => t!("ask_language"),
            Row::Keymap => t!("ask_keymap"),
            Row::Ntp => t!("row_ntp"),
        }
        .into_owned()
    }

    /// What the row says now, to start the box from.
    pub fn current(self, snapshot: &Snapshot) -> String {
        let host = snapshot.host.as_ref();
        match self {
            Row::Hostname => host.map(|h| {
                if h.static_name.is_empty() {
                    &h.hostname
                } else {
                    &h.static_name
                }
                .clone()
            }),
            Row::Pretty => host.map(|h| h.pretty.clone()),
            Row::Zone => snapshot.time.as_ref().map(|t| t.zone.clone()),
            Row::Language => snapshot.locale.as_ref().map(|l| l.lang.clone()),
            Row::Keymap => snapshot.locale.as_ref().map(|l| l.keymap.clone()),
            Row::Ntp => None,
        }
        .unwrap_or_default()
    }
}

/// The command for what was typed, or why it cannot be asked.
pub fn command_for(row: Row, text: &str, snapshot: &Snapshot) -> Result<Command, String> {
    let wrong = |e: check::SettingError| e.to_string();
    match row {
        Row::Hostname => check::hostname(text)
            .map(|()| Command::SetHostname(text.to_owned()))
            .map_err(wrong),
        Row::Pretty => check::pretty_hostname(text)
            .map(|()| Command::SetPretty(text.to_owned()))
            .map_err(wrong),
        Row::Zone => {
            check::timezone(text).map_err(wrong)?;
            if !snapshot.zones.is_empty() && !snapshot.zones.iter().any(|z| z == text) {
                return Err(t!("unknown_zone", zone = text).into_owned());
            }
            Ok(Command::SetZone(text.to_owned()))
        }
        Row::Language => check::locale(text)
            .map(|()| Command::SetLanguage(text.to_owned()))
            .map_err(wrong),
        Row::Keymap => check::keymap(text)
            .map(|()| Command::SetKeymap(text.to_owned()))
            .map_err(wrong),
        Row::Ntp => Err(t!("row_ntp").into_owned()),
    }
}

impl SystemPanel {
    /// `Enter` on the row under the cursor: the switch is flipped, the rest asks for text.
    pub(crate) fn act(&mut self) {
        let Some(snapshot) = self.snapshot().cloned() else {
            return;
        };
        let row = self.row();
        if row == Row::Ntp {
            match snapshot.time {
                Some(time) if time.can_ntp => self.send(Command::SetNtp(!time.ntp)),
                _ => self.notice = Some(t!("no_ntp").into_owned()),
            }
            return;
        }
        let form = LineForm::new(row.label(), row.question()).prefilled(&row.current(&snapshot));
        self.editing = Some(Editing { row, form });
    }

    /// A key while the box is open.
    pub(crate) fn type_in_form(&mut self, code: KeyCode) {
        self.notice = None;
        let Some(editing) = self.editing.as_mut() else {
            return;
        };
        let row = editing.row;
        match editing.form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.editing = None,
            LineOutcome::Submit(text) => self.submit(row, &text),
        }
    }

    /// What was typed is checked first; if it is wrong the box stays, with what was typed.
    fn submit(&mut self, row: Row, text: &str) {
        let Some(snapshot) = self.snapshot().cloned() else {
            return;
        };
        match command_for(row, text, &snapshot) {
            Ok(command) => {
                self.editing = None;
                self.send(command);
            }
            Err(reason) => self.notice = Some(reason),
        }
    }
}

#[cfg(test)]
mod tests;
