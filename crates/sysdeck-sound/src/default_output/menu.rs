//! What the menu of the sound indicator of the bar shows and does: the outputs, the level and
//! mute of the one in use, the mute of the microphone in use. Every change checks again, on
//! a reading of its own, that what the user saw is still there, and then acts on the server
//! the way the panel does (`pulse::act`).

use super::{
    Output,
    noise::{self, Noise},
};
use crate::{
    model::{Device, Snapshot, Target, at_percent, nudged, percent, plain},
    pulse::{act, read},
    sound::Action,
};

/// An output the user can make the one in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// What the server calls it: what is sent back to make it the default.
    pub id: String,
    pub label: String,
    pub default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub output: Output,
    /// The microphone in use, if there is one.
    pub input: Option<Output>,
    pub outputs: Vec<Choice>,
    /// Whether the system has a filter that takes the noise out of the microphone, and in which
    /// way it is used now.
    pub noise: Option<Noise>,
}

fn level_of(device: &Device) -> Output {
    Output {
        percent: percent(&device.volume),
        muted: device.muted,
    }
}

fn in_use(snapshot: &Snapshot, output: bool) -> Option<&Device> {
    snapshot
        .devices
        .iter()
        .find(|device| device.output == output && device.default)
}

fn view_of(snapshot: &Snapshot) -> Option<View> {
    let output = level_of(in_use(snapshot, true)?);
    Some(View {
        output,
        input: in_use(snapshot, false).map(level_of),
        noise: noise::of(&snapshot.devices),
        outputs: snapshot
            .devices
            .iter()
            .filter(|device| device.output)
            .map(|device| Choice {
                id: device.id.clone(),
                label: device.label.clone(),
                default: device.default,
            })
            .collect(),
    })
}

/// What the menu shows now. Blocks while it asks; `None` with no server or no output.
pub fn view() -> Option<View> {
    view_of(&read::snapshot().ok()?)
}

/// The action that does what `change` says on the snapshot, if it can be done.
fn action_of(snapshot: &Snapshot, change: &Change) -> Option<Action> {
    match change {
        Change::Mute { output, muted } => {
            let device = in_use(snapshot, *output)?;
            Some(Action::Mute {
                target: device.target(),
                muted: *muted,
            })
        }
        Change::Step { up } => {
            let device = in_use(snapshot, true)?;
            let now = percent(&device.volume);
            Some(Action::Volume {
                target: Target::Output(device.index),
                raw: at_percent(&device.volume, nudged(now, *up)),
            })
        }
        Change::Default { id } => {
            // Only an output that is there now: what the user saw may be gone.
            let known = snapshot
                .devices
                .iter()
                .any(|device| device.output && device.id == *id && plain(id));
            known.then(|| Action::Default {
                output: true,
                id: id.clone(),
            })
        }
        Change::Input { id } => {
            // Only a microphone or filter that is there now, and never an output.
            let known = snapshot
                .devices
                .iter()
                .any(|device| !device.output && device.id == *id && plain(id));
            known.then(|| Action::Default {
                output: false,
                id: id.clone(),
            })
        }
    }
}

/// What the user can ask of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The output in use (or the microphone in use) is muted or not.
    Mute {
        output: bool,
        muted: bool,
    },
    /// The output in use goes one step louder or quieter.
    Step {
        up: bool,
    },
    /// Makes this microphone (or filter) the one in use, as the choice of noise reduction does.
    Input {
        id: String,
    },
    Default {
        id: String,
    },
}

/// Does `change`, as the server is now. Says whether it was done.
pub fn apply(change: &Change) -> bool {
    let Ok(snapshot) = read::snapshot() else {
        return false;
    };
    action_of(&snapshot, change).is_some_and(|action| act::perform(&action).is_ok())
}

#[cfg(test)]
mod tests;
