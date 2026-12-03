//! Automatic power management: on a laptop the system profile follows the supply (full
//! performance on the mains, balanced on the battery) while sysdeck runs.
//!
//! It acts only when the supply **changes**, never when sysdeck starts and never on a timer, so
//! a profile chosen by hand is not undone a few seconds later. It asks without interaction
//! (a poll never prompts): when the authorization of polkit has lapsed the change is told and
//! left for the user, who switches it again with `A` or picks the profile by hand.
//!
//! This is not a service that outlives sysdeck: that belongs to the session service, which
//! comes later.

use sysdeck_core::{
    config::Store,
    power_profile::{Supply, auto_profile},
};

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    model::{Machine, Snapshot, SystemProfile},
    panel::PowerPanel,
    power::Command,
};

/// What the job knows between two readings.
pub struct Auto {
    pub on: bool,
    /// Whether the machine was on its battery at the last reading.
    last: Option<bool>,
}

impl Auto {
    pub fn new(on: bool) -> Self {
        Self { on, last: None }
    }

    /// The profile to apply because the supply changed since the last reading, if there is one.
    pub fn consider(&mut self, snapshot: &Snapshot) -> Option<SystemProfile> {
        let system = snapshot.system.as_ref()?;
        let was = self.last.replace(system.on_battery)?;
        if !self.on || was == system.on_battery {
            return None;
        }
        let wanted = auto_profile(Supply {
            machine: system.machine,
            on_battery: system.on_battery,
        })?;
        // What is already set is left alone; so is what this machine would refuse.
        let refused = system
            .profiles
            .iter()
            .any(|(p, why)| *p == wanted && why.is_some());
        (system.active != Some(wanted) && !refused).then_some(wanted)
    }
}

impl PowerPanel {
    /// `A`: turns automatic management on or off. Turning it on also puts the machine in the
    /// profile that suits its supply now, from this key press (so polkit may ask).
    pub(crate) fn toggle_auto(&mut self) {
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        if !applies(snapshot) {
            self.notice = Some(t!("auto_not_here").into_owned());
            return;
        }
        let on = !self.auto;
        let now = snapshot.system.as_ref().and_then(|s| {
            let wanted = auto_profile(Supply {
                machine: s.machine,
                on_battery: s.on_battery,
            })?;
            let refused = s
                .profiles
                .iter()
                .any(|(p, why)| *p == wanted && why.is_some());
            (s.active != Some(wanted) && !refused).then_some(wanted)
        });
        self.auto = on;
        self.send(Command::SetAuto(on));
        if let (true, Some(profile)) = (on, now) {
            self.send(Command::ApplySystem(profile));
        }
    }
}

/// The line that says whether the profile follows the supply.
pub(crate) fn line(on: bool) -> Line<'static> {
    let state = if on { t!("auto_on") } else { t!("auto_off") };
    Line::from(vec![
        Span::styled(
            format!("   {}: ", t!("auto_title")),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            state.into_owned(),
            Style::new()
                .fg(if on {
                    palette::good()
                } else {
                    palette::muted()
                })
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {}", t!("auto_what")),
            Style::new().fg(palette::muted()),
        ),
    ])
}

/// Whether the machine has anything to manage: only a laptop is ever unplugged.
pub fn applies(snapshot: &Snapshot) -> bool {
    snapshot
        .system
        .as_ref()
        .is_some_and(|s| s.machine == Machine::Laptop)
}

/// The saved choice, which is on when nothing was saved. Blocking: a small file.
pub fn saved() -> bool {
    Store::of_user().is_none_or(|store| store.load().config.auto_power_on())
}

/// Saves the choice. Blocking: a small file.
pub fn save(on: bool) -> Result<(), String> {
    let store = Store::of_user().ok_or_else(|| "no configuration folder".to_owned())?;
    store
        .update(|config| config.auto_power = Some(on))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
