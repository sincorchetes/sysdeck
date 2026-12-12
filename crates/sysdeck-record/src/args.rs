//! What `sysdeck-wm` tells the recorder when it starts it.

use std::ffi::OsString;

/// The longest name of a screen kept: it comes from the compositor, but it is only compared.
const LONGEST: usize = 64;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Record what the microphone of the session hears too.
    pub sound: bool,
    /// The screen to record, by name; the first one if none is said or it is not there.
    pub output: Option<String>,
}

/// `[--sound] [--output NAME]`. Anything else is an error: nobody else starts this program.
pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut args = Args::default();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--sound") => args.sound = true,
            Some("--output") => {
                let name = arguments
                    .next()
                    .ok_or("--output needs the name of a screen")?;
                let name = name.to_str().ok_or("the name of the screen is not text")?;
                args.output = Some(name.chars().take(LONGEST).collect());
            }
            _ => return Err(format!("unknown argument {}", argument.to_string_lossy())),
        }
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(words: &[&str]) -> Result<Args, String> {
        parse(words.iter().map(OsString::from))
    }

    #[test]
    fn with_nothing_it_records_the_first_screen_without_sound() {
        assert_eq!(parsed(&[]), Ok(Args::default()));
    }

    #[test]
    fn the_sound_and_the_screen_are_asked_for_in_any_order() {
        let wanted = Args {
            sound: true,
            output: Some("DP-1".to_owned()),
        };
        assert_eq!(parsed(&["--sound", "--output", "DP-1"]), Ok(wanted));
        let again = Args {
            sound: true,
            output: Some("DP-1".to_owned()),
        };
        assert_eq!(parsed(&["--output", "DP-1", "--sound"]), Ok(again));
    }

    #[test]
    fn anything_else_is_refused() {
        assert!(parsed(&["--output"]).is_err());
        assert!(parsed(&["--format", "gif"]).is_err());
        assert!(parsed(&["file.mp4"]).is_err());
    }

    #[test]
    fn a_name_that_is_too_long_is_cut() {
        let long = "x".repeat(500);
        let args = parsed(&["--output", &long]).unwrap();
        assert_eq!(args.output.unwrap().chars().count(), LONGEST);
    }
}
