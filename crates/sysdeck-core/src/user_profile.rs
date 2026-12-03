//! Power profiles of the user's own: a name and whatever the user wants set together (a system
//! profile, the savings of a laptop, how the battery is charged), kept in `config.toml`.
//!
//! The file is untrusted, so what is read is checked here and what cannot be right is dropped:
//! names are short, plain and not repeated, a key that is not one of the fixed lists is left
//! out, and at most [`MAX_PROFILES`] are kept. A profile holds **names from the fixed lists and
//! nothing else**: the services still take the same names and check them again.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{battery_charge::Mode, power_profile::Profile};

/// Most profiles of the user's own.
pub const MAX_PROFILES: usize = 8;
/// Longest name, in bytes.
pub const MAX_NAME: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserProfile {
    pub name: String,
    /// The system profile to apply, by key (`balanced`...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// USB autosuspend on or off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usb_autosuspend: Option<bool>,
    /// The power state of the link of SATA disks, on or off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sata_link_power: Option<bool>,
    /// How the battery is charged, by key (`limit-80`...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charge: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileError {
    /// A name is 1 to 32 characters with no control characters.
    Name,
    /// It sets nothing, so it would do nothing.
    Empty,
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => "a name is 1 to 32 characters with no control characters",
            Self::Empty => "set at least one thing, or the profile would do nothing",
        })
    }
}

impl std::error::Error for ProfileError {}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name == name.trim()
        && !name.chars().any(char::is_control)
}

impl UserProfile {
    pub fn system_profile(&self) -> Option<Profile> {
        self.system.as_deref().and_then(Profile::from_key)
    }

    pub fn charge_mode(&self) -> Option<Mode> {
        self.charge.as_deref().and_then(Mode::from_key)
    }

    /// Whether it sets nothing that is known.
    pub fn is_empty(&self) -> bool {
        self.system_profile().is_none()
            && self.usb_autosuspend.is_none()
            && self.sata_link_power.is_none()
            && self.charge_mode().is_none()
    }

    pub fn check(&self) -> Result<(), ProfileError> {
        if !is_name(&self.name) {
            return Err(ProfileError::Name);
        }
        if self.is_empty() {
            return Err(ProfileError::Empty);
        }
        Ok(())
    }

    /// The same profile with what cannot be right taken out: a key that is not on its list.
    fn cleaned(mut self) -> Self {
        self.system = self.system.filter(|k| Profile::from_key(k).is_some());
        self.charge = self.charge.filter(|k| Mode::from_key(k).is_some());
        self
    }
}

/// What was read, checked: only profiles that pass, no name twice, at most [`MAX_PROFILES`].
pub fn sanitized(profiles: Vec<UserProfile>) -> Vec<UserProfile> {
    let mut kept: Vec<UserProfile> = vec![];
    for profile in profiles.into_iter().map(UserProfile::cleaned) {
        if profile.check().is_ok() && !kept.iter().any(|p| p.name == profile.name) {
            kept.push(profile);
        }
    }
    kept.truncate(MAX_PROFILES);
    kept
}

/// Why a profile cannot be saved among `existing`, if it cannot. `replacing` is the name of
/// the one being edited, which may keep its own name.
pub fn can_save(
    existing: &[UserProfile],
    replacing: Option<&str>,
    profile: &UserProfile,
) -> Result<(), SaveError> {
    profile.check().map_err(SaveError::Invalid)?;
    let taken = existing
        .iter()
        .any(|p| p.name == profile.name && Some(p.name.as_str()) != replacing);
    if taken {
        return Err(SaveError::Taken);
    }
    if replacing.is_none() && existing.len() >= MAX_PROFILES {
        return Err(SaveError::Full);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    Invalid(ProfileError),
    /// Another profile has that name.
    Taken,
    /// There are already as many as can be kept.
    Full,
}

#[cfg(test)]
mod tests;
