//! What `sysdeck-wm` tells the recorder when it starts it, taken from what `cli` has read.

use std::ffi::OsString;
use std::path::PathBuf;

use sysdeck_cli::Parsed;

use crate::frames::Crop;
use crate::quality::Quality;
use crate::session::Target;
use crate::sound::Sound;

/// The longest name of a screen kept: it comes from the compositor, but it is only compared.
const LONGEST: usize = 64;

/// The longest path of a folder taken: what the system takes of one.
const LONGEST_PATH: usize = 4096;

/// A folder as it is taken: complete, with no `..` to go somewhere else, and of a size a path has.
fn is_folder(path: &std::path::Path) -> bool {
    path.is_absolute()
        && path.as_os_str().len() <= LONGEST_PATH
        && !path.as_os_str().as_encoded_bytes().contains(&0)
        && path
            .components()
            .all(|part| !matches!(part, std::path::Component::ParentDir))
}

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
    /// How much of each picture the encoder keeps.
    pub quality: Quality,
    /// Where the video is saved, instead of `~/Videos`.
    pub folder: Option<PathBuf>,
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

/// The four numbers that follow `--area`: a part of the screen that is something.
fn area(numbers: &[OsString]) -> Result<Crop, &'static str> {
    const FOUR: &str = "--area needs four numbers";
    let [x, y, width, height] = numbers else {
        return Err(FOUR);
    };
    let number = |word: &OsString| -> Result<u32, &'static str> {
        word.to_str().and_then(|word| word.parse().ok()).ok_or(FOUR)
    };
    let (x, y, width, height) = (number(x)?, number(y)?, number(width)?, number(height)?);
    if width == 0 || height == 0 {
        return Err("the area is nothing");
    }
    Ok(Crop {
        x,
        y,
        width,
        height,
    })
}

/// `[--sound mic|desktop|both] [--quality low|medium|high] [--folder PATH] [--output NAME]
/// [--area X Y WIDTH HEIGHT]`, or `--window ID` in place of the last two, as the table of `cli`
/// has read them. Anything else is an error: nobody else starts this program.
pub fn from_parsed(parsed: &Parsed<'_>) -> Result<Args, String> {
    let mut args = Args::default();
    for (name, value) in &parsed.given {
        let word = value.as_deref().unwrap_or_default();
        match *name {
            "sound" => {
                args.sound = Sound::parse(word).ok_or("--sound needs mic, desktop or both")?;
            }
            "output" => args.output = Some(word.chars().take(LONGEST).collect()),
            "area" => args.area = Some(area(&parsed.rest)?),
            "window" => {
                let word = Some(word).filter(|word| is_identifier(word));
                args.window = Some(word.ok_or("--window needs an identifier")?.to_owned());
            }
            "quality" => {
                args.quality = Quality::parse(word).ok_or("--quality needs low, medium or high")?;
            }
            "folder" => {
                let path = PathBuf::from(word);
                if !is_folder(&path) {
                    return Err("--folder needs a complete path with no `..`".to_owned());
                }
                args.folder = Some(path);
            }
            _ => return Err(format!("unknown argument --{name}")),
        }
    }
    // The numbers are the ones of `--area`, and of nothing else.
    if args.area.is_none()
        && let Some(stray) = parsed.rest.first()
    {
        return Err(format!("unknown argument {}", stray.to_string_lossy()));
    }
    // An area is a part of a screen, and a window is not one.
    if args.window.is_some() && (args.area.is_some() || args.output.is_some()) {
        return Err("a window is recorded alone: not with a screen or an area".to_owned());
    }
    Ok(args)
}

#[cfg(test)]
mod tests;
