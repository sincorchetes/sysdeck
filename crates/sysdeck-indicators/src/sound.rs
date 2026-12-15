//! The sound indicator: the level and the mute of the output in use, read from the sound
//! server like the Audio panel reads it.

use sysdeck_sound::default_output::{self, Output};

use crate::{
    state::{Sound, State},
    watcher::Server,
};

/// What the bar shows of an output.
pub fn state_of(output: Option<Output>) -> Option<State> {
    output.map(|output| {
        if output.muted {
            State::Sound(Sound::Muted)
        } else {
            State::Sound(Sound::Level(
                u8::try_from(output.percent).unwrap_or(u8::MAX),
            ))
        }
    })
}

fn read() -> Option<State> {
    state_of(default_output::read())
}

/// The real server.
pub const PIPEWIRE: Server = Server {
    read,
    follow: default_output::follow,
};

#[cfg(test)]
mod tests;
