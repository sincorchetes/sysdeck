//! The commands that change how the machine boots, for the user to run: sysdeck only writes
//! them in a terminal. Nothing that writes a boot loader or the firmware can be sandboxed.
//!
//! Whatever goes into a command is either of ours or has passed a check of its characters.

use crate::read::Firmware;

mod efi;
mod kernel;
mod loader;
mod secure;

/// Longest a boot menu may be told to wait, in seconds.
pub const MAX_TIMEOUT: u32 = 600;

/// What the user asked to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The default of systemd-boot, and forgetting it.
    Default(String),
    ClearDefault,
    Timeout(String),
    /// The loader's settings file.
    Edit,
    GrubOnce(String),
    GrubDefault(String),
    EfiNext(u16),
    EfiClearNext,
    EfiOrder(Vec<u16>),
    EfiActive(u16, bool),
    /// An entry and what the user typed to confirm it.
    EfiDelete(u16, String),
    EfiTimeout(String),
    AddParameter(String),
    RemoveParameter(String),
    SecureStatus,
    SecureVerify,
    CreateKeys,
    EnrollKeys,
    Sign(String),
    OwnerKey(String),
}

impl Change {
    /// What a declarative system does not keep in its configuration: the firmware's own
    /// variables, a one-time choice, the keys, and a default set by hand that would win.
    fn outside_configuration(&self) -> bool {
        !matches!(
            self,
            Change::Default(_)
                | Change::Timeout(_)
                | Change::Edit
                | Change::GrubDefault(_)
                | Change::AddParameter(_)
                | Change::RemoveParameter(_)
                | Change::Sign(_)
                | Change::OwnerKey(_)
        )
    }
}

/// A command, and what to warn of before it is written (a key of the catalog).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub line: String,
    pub warning: Option<&'static str>,
}

/// Why there is no command for a change; the words are in the catalog under `refusal.`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Declarative,
    NotSystemdBoot,
    NotGrub,
    Entry,
    Timeout,
    NoDefault,
    NoNext,
    Current,
    Mistyped,
    Parameter,
    Essential,
    Path,
    NoSbctl,
    NoMokutil,
    NotSetupMode,
    NoWay,
}

impl Refusal {
    pub fn key(self) -> &'static str {
        match self {
            Refusal::Declarative => "refusal.declarative",
            Refusal::NotSystemdBoot => "refusal.not_systemd_boot",
            Refusal::NotGrub => "refusal.not_grub",
            Refusal::Entry => "refusal.entry",
            Refusal::Timeout => "refusal.timeout",
            Refusal::NoDefault => "refusal.no_default",
            Refusal::NoNext => "refusal.no_next",
            Refusal::Current => "refusal.current",
            Refusal::Mistyped => "refusal.mistyped",
            Refusal::Parameter => "refusal.parameter",
            Refusal::Essential => "refusal.essential",
            Refusal::Path => "refusal.path",
            Refusal::NoSbctl => "refusal.no_sbctl",
            Refusal::NoMokutil => "refusal.no_mokutil",
            Refusal::NotSetupMode => "refusal.not_setup_mode",
            Refusal::NoWay => "refusal.no_way",
        }
    }
}

pub type Written = Result<Command, Refusal>;

fn plain(line: impl Into<String>) -> Written {
    Ok(Command {
        line: line.into(),
        warning: None,
    })
}

fn warned(line: impl Into<String>, warning: &'static str) -> Written {
    Ok(Command {
        line: line.into(),
        warning: Some(warning),
    })
}

fn seconds(text: &str) -> Result<u32, Refusal> {
    text.parse()
        .ok()
        .filter(|s| *s <= MAX_TIMEOUT)
        .ok_or(Refusal::Timeout)
}

pub fn command(change: &Change, firmware: &Firmware, declarative: bool) -> Written {
    if declarative && !change.outside_configuration() {
        return Err(Refusal::Declarative);
    }
    match change {
        Change::Default(_)
        | Change::ClearDefault
        | Change::Timeout(_)
        | Change::Edit
        | Change::GrubOnce(_)
        | Change::GrubDefault(_) => loader::command(change, firmware),
        Change::EfiNext(_)
        | Change::EfiClearNext
        | Change::EfiOrder(_)
        | Change::EfiActive(..)
        | Change::EfiDelete(..)
        | Change::EfiTimeout(_) => efi::command(change, &firmware.menu),
        Change::AddParameter(word) => kernel::add(word, firmware.tool),
        Change::RemoveParameter(word) => kernel::remove(word, firmware.tool),
        Change::SecureStatus
        | Change::SecureVerify
        | Change::CreateKeys
        | Change::EnrollKeys
        | Change::Sign(_)
        | Change::OwnerKey(_) => secure::command(change, firmware),
    }
}

#[cfg(test)]
mod tests;
