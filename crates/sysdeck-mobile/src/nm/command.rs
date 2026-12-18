//! What the panel can ask for, and what comes back.

use sysdeck_core::gsm_profile::GsmProfile;

use crate::model::Pin;

/// What the user can ask NetworkManager and ModemManager to do. Paths are their own
/// object paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Connects a modem with a saved profile.
    Connect { device: String, profile: String },
    /// Takes the modem down.
    Disconnect { device: String },
    /// Gives the SIM its PIN (ModemManager asks polkit itself).
    Unlock { sim: String, pin: Pin },
    /// Saves a new profile.
    Create { profile: Box<GsmProfile> },
    /// Saves a profile that exists. Without a password or PIN, it keeps its own.
    Save {
        path: String,
        profile: Box<GsmProfile>,
    },
    /// Deletes a saved profile, with its password and PIN.
    Delete { path: String, uuid: String },
    /// Reads a profile, to edit it. The job answers with
    /// [`crate::job::Message::Loaded`], not with a plain result.
    Load { path: String },
}

/// What a command that worked has to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// It was done; there is nothing to show.
    Done,
    /// The profile a [`Command::Load`] asked for.
    Loaded(Box<GsmProfile>),
}
