//! What the user can ask of the power service, and what each thing asked needs afterwards.

use sysdeck_core::{
    dbus::UnitAction, logind_dropin::Dropin, session_power::SessionPower, user_profile::UserProfile,
};

use crate::model::{ChargeMode, Saving, SystemProfile};

/// What the user can ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Use this profile, by the daemon's name for it.
    Set(String),
    /// Read everything again.
    Refresh,
    /// Apply a system profile through `sysdeck-powerd`.
    ApplySystem(SystemProfile),
    /// Apply a system profile because the supply changed: it never asks for a password.
    ApplyAuto(SystemProfile),
    /// Turn automatic power management on or off, and remember it.
    SetAuto(bool),
    /// Switch a saving of the hardware on or off through `sysdeck-powerd`.
    SetSaving { saving: Saving, on: bool },
    /// Choose how the battery is charged through `sysdeck-powerd`.
    SetCharge(ChargeMode),
    /// Save a profile of the user's, replacing the one called `replacing` if there is one.
    SaveProfile {
        replacing: Option<String>,
        profile: UserProfile,
    },
    /// Forget a profile of the user's.
    DeleteProfile(String),
    /// Read what is chosen for the lid and idleness, to edit it.
    ReadSession,
    /// Remember what is chosen for the lid and idleness.
    SaveSession(SessionPower),
    /// Read what the drop-in of logind says, to edit it.
    ReadLogind,
    /// Have `sysdeck-logindd` write it, and logind read it.
    WriteLogind(Dropin),
    /// Do these one after another, stopping at the first that does not work.
    Sequence(Vec<Command>),
    /// Do something to the systemd unit that runs the scheduler of the CPU.
    Scheduler { unit: String, action: UnitAction },
}

impl Command {
    /// Whether it changes the list of profiles of the user's, which is then sent again.
    pub fn changes_profiles(&self) -> bool {
        matches!(
            self,
            Command::SaveProfile { .. } | Command::DeleteProfile(_)
        )
    }

    /// Whether what it does is not announced by a signal, so the state is read again after it.
    pub fn rereads(&self) -> bool {
        matches!(
            self,
            Command::Refresh
                | Command::ApplySystem(_)
                | Command::ApplyAuto(_)
                | Command::SetSaving { .. }
                | Command::SetCharge(_)
                | Command::Sequence(_)
                | Command::Scheduler { .. }
        )
    }
}
