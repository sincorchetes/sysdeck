//! What `sysdeck-wm` tells the recorder when it starts it.

use std::ffi::OsString;

use crate::frames::Crop;
use crate::sound::Sound;

/// The longest name of a screen kept: it comes from the compositor, but it is only compared.
const LONGEST: usize = 64;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Record what the microphone of the session hears too.
    pub sound: Sound,
    /// The screen to record, by name; the first one if none is said or it is not there.
    pub output: Option<String>,
    /// Only this part of the screen, in the pixels of its picture.
    pub area: Option<Crop>,
}

/// `[--sound mic|desktop|both] [--output NAME] [--area X Y WIDTH HEIGHT]`. Anything else is an error: nobody
/// else starts this program.
pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut args = Args::default();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--sound") => {
                let word = arguments
                    .next()
                    .ok_or("--sound needs mic, desktop or both")?;
                let sound = word.to_str().and_then(Sound::parse);
                args.sound = sound.ok_or("--sound needs mic, desktop or both")?;
            }
            Some("--output") => {
                let name = arguments
                    .next()
                    .ok_or("--output needs the name of a screen")?;
                let name = name.to_str().ok_or("the name of the screen is not text")?;
                args.output = Some(name.chars().take(LONGEST).collect());
            }
            Some("--area") => {
                let mut number = || -> Result<u32, String> {
                    let word = arguments.next().ok_or("--area needs four numbers")?;
                    word.to_str()
                        .and_then(|word| word.parse().ok())
                        .ok_or_else(|| "--area needs four numbers".to_owned())
                };
                let (x, y, width, height) = (number()?, number()?, number()?, number()?);
                if width == 0 || height == 0 {
                    return Err("the area is nothing".to_owned());
                }
                args.area = Some(Crop {
                    x,
                    y,
                    width,
                    height,
                });
            }
            _ => return Err(format!("unknown argument {}", argument.to_string_lossy())),
        }
    }
    Ok(args)
}

#[cfg(test)]
mod tests;
