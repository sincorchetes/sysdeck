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
    pub act: Option<Action>,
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
        let act = before.and_then(|before| {
            let closed = now.lid_closed && !before.lid_closed && !now.docked;
            lid.filter(|action| closed && *action != Action::Nothing)
                .or_else(|| low_battery(power, before, now))
        });
        Orders {
            hold_lid: lid.is_some(),
            act,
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
