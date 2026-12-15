//! The power profile indicator: how the machine is set to spend power, read from
//! `power-profiles-daemon` and the system profiles like the Power panel reads them. There is
//! no icon when the daemon is not there.

use sysdeck_power::indicator::{self, View};

use crate::{
    state::{Mode, State},
    watcher::Server,
};

/// The mode a profile of the daemon is, by its name.
fn mode_of_daemon(name: &str) -> Option<Mode> {
    match name {
        "power-saver" => Some(Mode::Saver),
        "balanced" => Some(Mode::Balanced),
        "performance" => Some(Mode::Performance),
        _ => None,
    }
}

/// What the bar shows of the view: the profile of the daemon in use, else the system profile
/// in use, else balanced (a profile of the daemon that has a name of its own).
pub fn state_of(view: Option<View>) -> Option<State> {
    use sysdeck_core::power_profile::Profile;

    view.map(|view| {
        let mode = mode_of_daemon(&view.active)
            .or_else(|| {
                view.system_active.map(|profile| match profile {
                    Profile::FullPerformance | Profile::Performance => Mode::Performance,
                    Profile::Balanced => Mode::Balanced,
                    Profile::PowerSave => Mode::Saver,
                })
            })
            .unwrap_or(Mode::Balanced);
        State::Profile(mode)
    })
}

fn read() -> Option<State> {
    state_of(indicator::read())
}

/// The daemon and UPower.
pub const POWER_DAEMON: Server = Server {
    read,
    follow: indicator::follow,
};

#[cfg(test)]
mod tests;
