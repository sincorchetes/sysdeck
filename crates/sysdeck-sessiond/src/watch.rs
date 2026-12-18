//! What to do about what the machine says now, given what it said before. No D-Bus here.

use sysdeck_core::session_power::{Action, SessionPower, Supply};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub supply: Supply,
    pub lid_closed: bool,
    /// A docked machine keeps working with its lid closed, as logind has it.
    pub docked: bool,
    /// The charge in percent; `None` with no battery.
    pub charge: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orders {
    /// Whether the lid is sysdeck's to handle: only while the user chose something for it.
    pub hold_lid: bool,
    /// The same for the power button.
    pub hold_power_key: bool,
    pub act: Option<Action>,
    /// The charge, when `act` is because the battery became low.
    pub low_battery: Option<u8>,
}

impl Orders {
    /// Whether what caused the order is still so on a fresh reading. The machine is looked at
    /// once and acted on a moment later; in between the lid may have been opened or the charger
    /// plugged in, and a machine must not sleep or power off for a reason that is gone.
    pub fn still_holds(&self, now: &Reading) -> bool {
        match (self.act, self.low_battery) {
            (None, _) => true,
            (Some(_), Some(_)) => now.supply == Supply::Battery,
            (Some(_), None) => now.lid_closed && !now.docked,
        }
    }
}

/// Remembers the last reading, so that only a change is acted on and never the state sysdeck
/// finds when it starts.
#[derive(Debug, Default)]
pub struct Watch {
    last: Option<Reading>,
}

impl Watch {
    pub fn read(&mut self, power: &SessionPower, now: Reading) -> Orders {
        let before = self.last.replace(now);
        let lid = power.on(now.supply).lid_action();
        let closed = before.is_some_and(|b| now.lid_closed && !b.lid_closed && !now.docked);
        let by_lid = lid.filter(|action| closed && *action != Action::Nothing);
        let by_battery = before.and_then(|before| low_battery(power, before, now));
        Orders {
            hold_lid: lid.is_some(),
            hold_power_key: power.on(now.supply).power_button_action().is_some(),
            act: by_lid.or(by_battery),
            low_battery: by_lid
                .is_none()
                .then_some(now.charge)
                .flatten()
                .filter(|_| by_battery.is_some()),
        }
    }
}

fn low_battery(power: &SessionPower, before: Reading, now: Reading) -> Option<Action> {
    if now.supply != Supply::Battery {
        return None;
    }
    power.on_charge_change(before.charge?, now.charge?)
}

#[cfg(test)]
mod tests;
