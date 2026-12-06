//! What the panel shows, in its own terms. Everything that comes from the bus is untrusted
//! and is cleaned and bounded on the way in (see `parse`).

pub use sysdeck_core::battery_charge::Mode as ChargeMode;
/// Most profiles, holds and batteries taken from the bus.
pub use sysdeck_core::power_profile::{Machine, Profile as SystemProfile, Refusal};
pub use sysdeck_core::power_saving::{Saving, State as SavingState};

pub const MAX_PROFILES: usize = 8;
pub const MAX_HOLDS: usize = 32;
pub const MAX_BATTERIES: usize = 4;
/// The longest text taken from the bus.
pub const MAX_TEXT: usize = 120;

/// A power profile the daemon offers. `name` is the daemon's own (`performance`,
/// `balanced`, `power-saver`) and is what is sent back to choose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub driver: String,
}

/// A program that asked to keep a profile while it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    pub profile: String,
    pub application: String,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charge {
    Charging,
    Discharging,
    Empty,
    Full,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Battery {
    pub model: String,
    pub percentage: u8,
    pub charge: Charge,
    /// Minutes until it is empty (discharging) or full (charging), when UPower knows.
    pub minutes: Option<u32>,
    /// What it draws or takes, in milliwatts.
    pub milliwatts: Option<u32>,
    /// How much of its design capacity it still holds, in percent.
    pub health: Option<u8>,
}

/// The ways this machine takes to charge its battery, and the one in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeControl {
    pub modes: Vec<ChargeMode>,
    /// The mode whose settings are exactly what is set now, if there is one.
    pub active: Option<ChargeMode>,
}

/// The system profiles (applied by `sysdeck-powerd`): which one is in use, and which this
/// machine takes. Read from `/sys`, which anyone may read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    pub machine: Machine,
    pub on_battery: bool,
    /// The governor the processors have now (`schedutil`, `performance`), when the kernel says.
    pub governor: Option<String>,
    /// The profile whose settings are exactly what is set now, if there is one.
    pub active: Option<SystemProfile>,
    /// Each profile, with why it is not taken here when it is not.
    pub profiles: Vec<(SystemProfile, Option<Refusal>)>,
    /// The savings this machine has, each with whether it is on. Only a laptop has them.
    pub savings: Vec<(Saving, SavingState)>,
    /// How the battery can be charged, when this machine lets software say it.
    pub charge: Option<ChargeControl>,
}

/// Where the power comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Supply {
    pub on_battery: bool,
    /// A laptop has a lid or a battery; a desktop has neither.
    pub laptop: bool,
    pub batteries: Vec<Battery>,
}
/// The scheduler of the CPU: the one of the kernel, or one loaded through sched_ext (scx).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheduler {
    /// The name sched_ext gives it (`lavd_1.1.4_...`); empty when the kernel's own is in charge.
    pub name: String,
    pub running: bool,
    /// Whether it takes every task, and how many it turned away.
    pub switch_all: Option<bool>,
    pub rejected: Option<u64>,
    /// How it was started, without the program: `--autopower`.
    pub args: Option<String>,
    /// The systemd unit that runs it, when it is one.
    pub unit: Option<String>,
    /// The machine's configuration is declarative (NixOS): what is permanent is chosen there.
    pub declarative: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub active: String,
    /// Why the performance profile is being held back, if it is.
    pub degraded: Option<String>,
    pub holds: Vec<Hold>,
    /// Whether the daemon goes to power saving by itself when the battery is low.
    pub battery_aware: Option<bool>,
    /// `None` when the kernel has no sched_ext.
    pub scheduler: Option<Scheduler>,
    /// `None` when the kernel offers no setting for a system profile to change.
    pub system: Option<System>,
    /// `None` when UPower is not there.
    pub supply: Option<Supply>,
}

/// The order the profiles are shown in: the most power first.
pub fn order(name: &str) -> usize {
    match name {
        "performance" => 0,
        "balanced" => 1,
        "power-saver" => 2,
        _ => 3,
    }
}

/// A text from the bus: control characters replaced, and bounded.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
