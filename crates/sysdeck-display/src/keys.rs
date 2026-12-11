//! The brightness keys of the desktop: one step of a light, with no screen to look at. It asks
//! logind the same way the panel does, so it has the same rules: a screen is never set below one
//! percent and nothing is asked of a light that is not there.

use std::path::Path;

use zbus::Connection;

use crate::{
    bus::{Command, Logind},
    model::{Device, Subsystem},
    read,
};

/// The direction of the key that goes around.
const CYCLE: i32 = 0;

/// Which light a key is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    Screen,
    Keyboard,
}

impl Light {
    /// From the word a key bind passes: `screen-up`, `keyboard-down`... `keyboard-cycle` is
    /// the single key of some laptops: brighter, and off again after the brightest.
    pub fn parse(word: &str) -> Option<(Self, i32)> {
        let (light, way) = word.split_once('-')?;
        let direction = match way {
            "up" => 1,
            "down" => -1,
            "cycle" if light == "keyboard" => CYCLE,
            _ => return None,
        };
        match light {
            "screen" => Some((Self::Screen, direction)),
            "keyboard" => Some((Self::Keyboard, direction)),
            _ => None,
        }
    }

    fn subsystem(self) -> Subsystem {
        match self {
            Self::Screen => Subsystem::Backlight,
            Self::Keyboard => Subsystem::Leds,
        }
    }
}

/// What one press asks: the first light of that kind goes one step.
fn plan(lights: &[Device], light: Light, direction: i32) -> Option<Command> {
    let device = lights.iter().find(|d| d.subsystem == light.subsystem())?;
    Some(Command::Set {
        subsystem: device.subsystem,
        name: device.name.clone(),
        value: match direction {
            CYCLE if device.value >= device.max => 0,
            CYCLE => device.stepped(1),
            _ => device.stepped(direction),
        },
    })
}

/// One step of a light, read from `sys` and asked of logind. A machine without that light says so.
pub async fn step(sys: &Path, light: Light, direction: i32) -> Result<u8, String> {
    let lights = read::read(sys);
    let command = plan(&lights, light, direction).ok_or("there is no such light here")?;
    let system = Connection::system().await.map_err(|e| e.to_string())?;
    Logind::new(system).run(&command, &lights).await?;
    Ok(left(&lights, &command))
}

/// The percent a light is at once `command` is done.
fn left(lights: &[Device], command: &Command) -> u8 {
    let Command::Set { name, value, .. } = command else {
        return 0;
    };
    let max = lights.iter().find(|d| d.name == *name).map_or(0, |d| d.max);
    let percent = (u64::from(*value) * 100 + u64::from(max / 2))
        .checked_div(u64::from(max))
        .unwrap_or(0);
    u8::try_from(percent.min(100)).unwrap_or(0)
}

#[cfg(test)]
mod tests;
