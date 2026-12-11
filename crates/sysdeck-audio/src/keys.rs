//! The volume keys of the desktop: one step of what is used by default, with no screen to look
//! at. It asks the sound server the same way the panel does.

use crate::{
    model::{Device, Snapshot, at_percent, nudged, percent},
    pulse::Pulse,
    sound::{Action, Sound, Trouble},
};

/// A key raises the volume up to here: amplifying past it is chosen in the panel.
const LOUDEST: u32 = 100;
/// The microphone with noise taken out, as the NixOS module names it for PipeWire.
pub const NOISE_CANCELLING: &str = "sysdeck_noise_cancel";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Mute,
    MicMute,
    /// Changes between the microphone as it is and the one with noise taken out.
    NoiseCancel,
}

impl Key {
    /// From the word a key bind passes.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "mute" => Some(Self::Mute),
            "mic-mute" => Some(Self::MicMute),
            "noise-cancel" => Some(Self::NoiseCancel),
            _ => None,
        }
    }
}

/// What one press asks of the default output, or of the default input for the microphone.
fn plan(snapshot: &Snapshot, key: Key) -> Option<Action> {
    if key == Key::NoiseCancel {
        return other_microphone(snapshot);
    }
    let output = key != Key::MicMute;
    let device = snapshot
        .devices
        .iter()
        .find(|device| device.default && device.output == output)?;
    Some(match key {
        Key::Up | Key::Down => volume(device, key == Key::Up),
        _ => Action::Mute {
            target: device.target(),
            muted: !device.muted,
        },
    })
}

/// From the filtered microphone to the first of the others, or to the filtered one.
/// `None` where there is no filtered one, or nothing to go back to.
fn other_microphone(snapshot: &Snapshot) -> Option<Action> {
    let inputs = || snapshot.devices.iter().filter(|device| !device.output);
    let filtered = inputs().find(|device| device.id == NOISE_CANCELLING)?;
    let to = if filtered.default {
        inputs().find(|device| device.id != NOISE_CANCELLING)?
    } else {
        filtered
    };
    Some(Action::Default {
        output: false,
        id: to.id.clone(),
    })
}

fn volume(device: &Device, up: bool) -> Action {
    let now = percent(&device.volume);
    let to = nudged(now, up);
    // Up never lowers what the panel set above the loudest of the keys.
    let to = if up { to.min(LOUDEST.max(now)) } else { to };
    Action::Volume {
        target: device.target(),
        raw: at_percent(&device.volume, to),
    }
}

/// How what was pressed for is left, to be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    Level { percent: u8, muted: bool },
    NoiseCancelling(bool),
}

/// What the device will be once `action` is done.
fn left(snapshot: &Snapshot, action: &Action) -> Left {
    let device = |target| snapshot.devices.iter().find(|d| d.target() == target);
    let (volume, muted) = match action {
        Action::Volume { target, raw } => (percent(raw), device(*target).is_some_and(|d| d.muted)),
        Action::Mute { target, muted } => {
            (device(*target).map_or(0, |d| percent(&d.volume)), *muted)
        }
        Action::Default { id, .. } => return Left::NoiseCancelling(id == NOISE_CANCELLING),
        Action::Profile { .. } => (0, false),
    };
    Left::Level {
        percent: u8::try_from(volume).unwrap_or(u8::MAX),
        muted,
    }
}

async fn press_on(sound: &dyn Sound, key: Key) -> Result<Left, Trouble> {
    let snapshot = sound.read().await?;
    let action = plan(&snapshot, key)
        .ok_or_else(|| Trouble::Other("there is no such device here".to_owned()))?;
    let result = left(&snapshot, &action);
    sound.act(action).await?;
    Ok(result)
}

/// One press, on the sound server of the user.
pub async fn press(key: Key) -> Result<Left, String> {
    press_on(&Pulse, key)
        .await
        .map_err(|trouble| match trouble {
            Trouble::NoServer => "there is no sound server".to_owned(),
            Trouble::Other(why) => why,
        })
}

#[cfg(test)]
mod tests;
