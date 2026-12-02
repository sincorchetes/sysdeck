//! The form where how a saved network behaves is edited: connecting by itself, its
//! priority, whether it is metered, the hardware address it shows, and the access point,
//! band and power saving it may use.

use crossterm::event::KeyCode;
use sysdeck_core::wifi_settings::{
    Band, Invalid, MacMode, Metered, PowerSave, WifiSettings, validate,
};

use crate::hidden::around;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Autoconnect,
    Priority,
    Metered,
    Mac,
    Bssid,
    Band,
    PowerSave,
}

pub const FIELDS: [Field; 7] = [
    Field::Autoconnect,
    Field::Priority,
    Field::Metered,
    Field::Mac,
    Field::Bssid,
    Field::Band,
    Field::PowerSave,
];

const METERED: [Metered; 3] = [Metered::Unknown, Metered::Yes, Metered::No];
const BANDS: [Band; 3] = [Band::Any, Band::A, Band::Bg];
const POWER: [PowerSave; 4] = [
    PowerSave::Default,
    PowerSave::Ignore,
    PowerSave::Disable,
    PowerSave::Enable,
];
/// Longest text of a number or a hardware address typed here.
const MAX_TYPED: usize = 17;

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancelled,
    /// The settings to save.
    Apply(WifiSettings),
}

pub struct SettingsForm {
    /// The name of the network, for the title.
    pub name: String,
    pub autoconnect: bool,
    pub priority: String,
    pub metered: Metered,
    pub mac: MacMode,
    pub bssid: String,
    pub band: Band,
    pub power_save: PowerSave,
    pub focus: Field,
    pub refusal: Option<Invalid>,
    /// Waiting for a yes to save.
    pub confirming: bool,
    /// The hardware addresses that can be chosen: a hand-set one is kept among them.
    macs: Vec<MacMode>,
}

impl SettingsForm {
    pub fn new(name: String, settings: &WifiSettings) -> Self {
        let mut macs = vec![
            MacMode::Default,
            MacMode::Permanent,
            MacMode::Preserve,
            MacMode::Random,
            MacMode::Stable,
        ];
        if matches!(settings.mac, MacMode::Fixed(_)) {
            macs.push(settings.mac.clone());
        }
        Self {
            name,
            autoconnect: settings.autoconnect,
            priority: settings.priority.to_string(),
            metered: settings.metered,
            mac: settings.mac.clone(),
            bssid: settings.bssid.clone(),
            band: settings.band,
            power_save: settings.power_save,
            focus: Field::Autoconnect,
            refusal: None,
            confirming: false,
            macs,
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        if self.confirming {
            return self.answer(code);
        }
        self.refusal = None;
        match code {
            KeyCode::Esc => return Outcome::Cancelled,
            KeyCode::Enter => self.review(),
            KeyCode::Tab | KeyCode::Down => self.move_focus(1),
            KeyCode::BackTab | KeyCode::Up => self.move_focus(-1),
            KeyCode::Right | KeyCode::Char(' ') if self.is_choice() => self.choose(1),
            KeyCode::Left if self.is_choice() => self.choose(-1),
            KeyCode::Char(c) => self.type_char(c),
            KeyCode::Backspace => {
                if let Some(text) = self.text() {
                    text.pop();
                }
            }
            _ => {}
        }
        Outcome::Open
    }

    fn answer(&mut self, code: KeyCode) -> Outcome {
        self.confirming = false;
        match (code, self.settings()) {
            (KeyCode::Char('y'), Some(settings)) => Outcome::Apply(settings),
            _ => Outcome::Open,
        }
    }

    /// The settings as typed, or `None` when the priority is not a number.
    fn settings(&self) -> Option<WifiSettings> {
        Some(WifiSettings {
            autoconnect: self.autoconnect,
            priority: self.priority.parse().ok()?,
            metered: self.metered,
            mac: self.mac.clone(),
            bssid: self.bssid.clone(),
            band: self.band,
            power_save: self.power_save,
        })
    }

    fn review(&mut self) {
        let checked = self
            .settings()
            .ok_or(Invalid::Priority)
            .and_then(|settings| validate(&settings));
        match checked {
            Ok(()) => self.confirming = true,
            Err(refusal) => {
                self.focus = if refusal == Invalid::Priority {
                    Field::Priority
                } else {
                    Field::Bssid
                };
                self.refusal = Some(refusal);
            }
        }
    }

    fn is_choice(&self) -> bool {
        !matches!(self.focus, Field::Priority | Field::Bssid)
    }

    fn move_focus(&mut self, delta: isize) {
        let at = FIELDS.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = FIELDS[around(at, delta, FIELDS.len())];
    }

    fn choose(&mut self, delta: isize) {
        match self.focus {
            Field::Autoconnect => self.autoconnect = !self.autoconnect,
            Field::Metered => self.metered = next(&METERED, self.metered, delta),
            Field::Mac => self.mac = next(&self.macs, self.mac.clone(), delta),
            Field::Band => self.band = next(&BANDS, self.band, delta),
            Field::PowerSave => self.power_save = next(&POWER, self.power_save, delta),
            Field::Priority | Field::Bssid => {}
        }
    }

    fn text(&mut self) -> Option<&mut String> {
        match self.focus {
            Field::Priority => Some(&mut self.priority),
            Field::Bssid => Some(&mut self.bssid),
            _ => None,
        }
    }

    fn type_char(&mut self, c: char) {
        let allowed = match self.focus {
            Field::Priority => c.is_ascii_digit() || c == '-',
            Field::Bssid => c.is_ascii_hexdigit() || c == ':',
            _ => false,
        };
        if let Some(text) = self.text()
            && allowed
            && text.len() < MAX_TYPED
        {
            text.push(c);
        }
    }
}

/// The choice after (or before) `current` in a ring of them.
fn next<T: Clone + PartialEq>(choices: &[T], current: T, delta: isize) -> T {
    let at = choices.iter().position(|c| *c == current).unwrap_or(0);
    choices[around(at, delta, choices.len())].clone()
}

#[cfg(test)]
mod tests;
