//! What `sysdeck-wm` tells the recorder when it starts it.

use std::ffi::OsString;

use crate::frames::Crop;
use crate::session::Target;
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
    /// A window instead of a screen, by the identifier the compositor lists it with.
    pub window: Option<String>,
}

impl Args {
    /// What is recorded: the window if there is one, otherwise the screen.
    pub fn target(&self) -> Target {
        match &self.window {
            Some(identifier) => Target::Window(identifier.clone()),
            None => Target::Screen(self.output.clone()),
        }
    }
}

/// An identifier of a window as the protocol has it: printable ASCII with no space, up to
/// thirty-two characters; some more are allowed here.
fn is_identifier(word: &str) -> bool {
    (1..=LONGEST).contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_graphic())
}

/// `[--sound mic|desktop|both] [--output NAME] [--area X Y WIDTH HEIGHT]`, or `--window ID` in place
/// of the last two. Anything else is an error: nobody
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
            Some("--window") => {
                let word = arguments.next().ok_or("--window needs an identifier")?;
                let word = word.to_str().filter(|word| is_identifier(word));
                args.window = Some(word.ok_or("--window needs an identifier")?.to_owned());
            }
            _ => return Err(format!("unknown argument {}", argument.to_string_lossy())),
        }
    }
    // An area is a part of a screen, and a window is not one.
    if args.window.is_some() && (args.area.is_some() || args.output.is_some()) {
        return Err("a window is recorded alone: not with a screen or an area".to_owned());
    }
    Ok(args)
}

#[cfg(test)]
mod tests;
