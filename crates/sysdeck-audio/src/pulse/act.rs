//! Doing what the user asked. What is asked is checked again here, whatever the panel did.

use std::ffi::CString;

use pulseaudio::protocol::{
    ChannelVolume, Command, SetCardProfileParams, SetDeviceMuteParams, SetDeviceVolumeParams,
    SetStreamMuteParams, SetStreamVolumeParams, Volume,
};

use super::wire::Conn;
use crate::{
    model::{MAX_CHANNELS, MAX_PERCENT, NORM, Target, plain},
    sound::{Action, Trouble},
};

pub(super) fn perform(action: &Action) -> Result<(), Trouble> {
    let command = command(action)?;
    Conn::open()?.tell(&command)
}

fn command(action: &Action) -> Result<Command, Trouble> {
    Ok(match action {
        Action::Volume { target, raw } => {
            let volume = channels(raw)?;
            match *target {
                Target::Output(index) => Command::SetSinkVolume(device_volume(index, volume)),
                Target::Input(index) => Command::SetSourceVolume(device_volume(index, volume)),
                Target::Stream(index) => {
                    Command::SetSinkInputVolume(SetStreamVolumeParams { index, volume })
                }
            }
        }
        Action::Mute { target, muted } => match *target {
            Target::Output(index) => Command::SetSinkMute(device_mute(index, *muted)),
            Target::Input(index) => Command::SetSourceMute(device_mute(index, *muted)),
            Target::Stream(index) => Command::SetSinkInputMute(SetStreamMuteParams {
                index,
                mute: *muted,
            }),
        },
        Action::Default { output, id } => {
            let name = name(id)?;
            if *output {
                Command::SetDefaultSink(name)
            } else {
                Command::SetDefaultSource(name)
            }
        }
        Action::Profile { card, profile } => Command::SetCardProfile(SetCardProfileParams {
            card_index: Some(*card),
            card_name: None,
            profile_name: name(profile)?,
        }),
    })
}

fn device_volume(index: u32, volume: ChannelVolume) -> SetDeviceVolumeParams {
    SetDeviceVolumeParams {
        device_index: Some(index),
        device_name: None,
        volume,
    }
}

fn device_mute(index: u32, mute: bool) -> SetDeviceMuteParams {
    SetDeviceMuteParams {
        device_index: Some(index),
        device_name: None,
        mute,
    }
}

fn name(text: &str) -> Result<CString, Trouble> {
    if !plain(text) {
        return Err(Trouble::Other("the name is not valid".into()));
    }
    CString::new(text).map_err(|e| Trouble::Other(e.to_string()))
}

/// The volume of each channel, if there are channels and none is louder than the panel allows.
fn channels(raw: &[u32]) -> Result<ChannelVolume, Trouble> {
    let top = NORM * MAX_PERCENT / 100;
    if raw.is_empty() || raw.len() > MAX_CHANNELS || raw.iter().any(|v| *v > top) {
        return Err(Trouble::Other("the volume is not valid".into()));
    }
    let mut volume = ChannelVolume::empty();
    raw.iter()
        .for_each(|v| volume.push(Volume::from_u32_clamped(*v)));
    Ok(volume)
}

#[cfg(test)]
mod tests;
