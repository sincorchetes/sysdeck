//! The program that encodes: `ffmpeg`, which gets the pictures on its input and writes the
//! file. What it is told is made here from values of ours only; nothing the compositor or a
//! program said goes into its arguments.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::quality::Quality;
use crate::sound::Sound;

/// What mixes the two inputs of sound, which are the second and the third of the program.
const MIX: &str = "[1:a][2:a]amix=inputs=2:duration=longest[sound]";

/// How many pictures a second the video has.
pub const RATE: u32 = 30;

/// What is recorded.
pub struct Recipe<'a> {
    pub width: u32,
    pub height: u32,
    /// The name `ffmpeg` gives to the bytes of a pixel.
    pub pixel: &'a str,
    pub sound: Sound,
    pub quality: Quality,
    pub file: &'a Path,
}

/// The arguments, in the order `ffmpeg` wants them: what comes in, then what goes out.
pub fn arguments(recipe: &Recipe<'_>) -> Vec<OsString> {
    let size = format!("{}x{}", recipe.width, recipe.height);
    let rate = RATE.to_string();
    // Pictures come when the screen is drawn, so the time they came at is what counts. The
    // size is made even, which the encoder needs, and the rate steady.
    let video = format!("scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p,fps={RATE}");
    let mut words: Vec<&str> = vec![
        "-hide_banner",
        "-loglevel",
        "error",
        // Never over a file that is there.
        "-n",
        "-use_wallclock_as_timestamps",
        "1",
        "-f",
        "rawvideo",
        "-pixel_format",
        recipe.pixel,
        "-video_size",
        &size,
        "-framerate",
        &rate,
        "-i",
        "pipe:0",
    ];
    let sources = recipe.sound.sources();
    for source in sources {
        // What the sound server of the session gives: the microphone, or what is played.
        words.extend([
            "-use_wallclock_as_timestamps",
            "1",
            "-f",
            "pulse",
            "-i",
            source,
        ]);
    }
    words.extend([
        "-vf",
        &video,
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        recipe.quality.crf(),
    ]);
    if sources.len() > 1 {
        // Both are mixed into one track; the pictures are the first input.
        words.extend(["-filter_complex", MIX, "-map", "0:v", "-map", "[sound]"]);
    }
    if !sources.is_empty() {
        // The sound is live and never ends: the pictures do, when their input is closed, and
        // the file is closed with them.
        words.extend(["-c:a", "aac", "-shortest"]);
    }
    let mut out: Vec<OsString> = words.into_iter().map(OsString::from).collect();
    out.push(recipe.file.as_os_str().to_owned());
    out
}

/// Starts it with a pipe for the pictures and another for what it says, which is only read
/// (`said.rs`) to tell the user why it failed.
pub fn spawn(program: &OsStr, recipe: &Recipe<'_>) -> io::Result<Child> {
    Command::new(program)
        .args(arguments(recipe))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
}

#[cfg(test)]
mod tests;
