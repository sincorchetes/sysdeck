//! One recording: pictures of the screen go, at a steady rate, to the program that encodes,
//! until the user asks to stop, the screen cannot be followed any more or the encoder dies.
//! Whatever ends it, the file is closed so that what was recorded can be played.

use std::error::Error;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use jiff::ZonedDateTime;
use sysdeck_capture::{Capturer, Next, Picture, PixelChannel, Spec};
use wayland_client::Connection;

use crate::ffmpeg::{self, RATE, Recipe};
use crate::frames::{Crop, frame, pixel_format};
use crate::output::file_name;
use crate::quality::Quality;
use crate::segments;
use crate::sound::Sound;

/// How long the screen may take to be followed before there is nothing to record.
const START_WAIT: Duration = Duration::from_secs(5);
/// How long the encoder may take to close the file once it has all the pictures.
pub const FINISH_WAIT: Duration = Duration::from_secs(15);

/// The most times in a row the size may change before a picture comes: a compositor that keeps
/// refusing the buffer is not followed.
const MOST_RESIZES: u32 = 5;

/// The newest picture not yet written.
type Slot = Arc<Mutex<Option<Picture>>>;

/// What the one that follows the screen is given to work with.
pub struct Feeding {
    pub stop: Arc<AtomicBool>,
    pub slot: Slot,
    pub spec: mpsc::Sender<Result<Spec, String>>,
}

/// Where the pictures come from: something that puts them in the slot until told to stop.
pub type Source = Box<dyn FnOnce(Feeding) + Send>;

/// What a recording is made with.
pub struct Settings<'a> {
    pub encoder: OsString,
    pub folder: &'a Path,
    pub sound: Sound,
    pub quality: Quality,
    /// Only this part of the screen, if there is one.
    pub crop: Option<Crop>,
    /// How long the encoder may take to close the file once it has all the pictures.
    pub finish_wait: Duration,
    /// Whether the user asked to stop.
    pub stop_asked: &'a dyn Fn() -> bool,
    /// Whether the recording is paused: while it is, nothing is recorded.
    pub paused: &'a dyn Fn() -> bool,
}

/// How the pictures of one piece of the video ended.
#[derive(Debug, PartialEq, Eq)]
enum Ended {
    Stopped,
    Paused,
}

/// Records until it ends, and says where the video is.
pub fn record(
    source: Source,
    settings: &Settings<'_>,
    now: &ZonedDateTime,
) -> Result<PathBuf, Box<dyn Error>> {
    let stop = Arc::new(AtomicBool::new(false));
    let slot = Slot::default();
    let (spec_tx, spec_rx) = mpsc::channel();
    let feeding = Feeding {
        stop: stop.clone(),
        slot: slot.clone(),
        spec: spec_tx,
    };
    thread::spawn(move || source(feeding));
    let spec = match spec_rx.recv_timeout(START_WAIT) {
        Ok(Ok(spec)) => spec,
        Ok(Err(error)) => return Err(error.into()),
        Err(RecvTimeoutError::Timeout) => return Err("the screen took too long to follow".into()),
        Err(RecvTimeoutError::Disconnected) => return Err("the screen was not followed".into()),
    };
    let result = encode(&spec, settings, now, &stop, &slot);
    // Whatever came of it, the screen is followed no more.
    stop.store(true, Ordering::Relaxed);
    result
}

fn encode(
    spec: &Spec,
    settings: &Settings<'_>,
    now: &ZonedDateTime,
    stop: &AtomicBool,
    slot: &Slot,
) -> Result<PathBuf, Box<dyn Error>> {
    let pixel =
        pixel_format(spec.format).ok_or("the pictures are in a format that is not known")?;
    // What is recorded is the part, or the whole screen; a part outside it is not recorded.
    let (width, height) = match settings.crop {
        Some(part) if part.fits(spec.width, spec.height) => (part.width, part.height),
        Some(_) => return Err("the area to record is not inside the screen".into()),
        None => (spec.width, spec.height),
    };
    let file = settings.folder.join(file_name(now));
    let size = (width, height);
    let mut parts = Vec::new();
    let recorded = record_parts(&file, pixel, size, settings, (stop, slot), &mut parts);
    // What was recorded is joined even if the end was bad, so that none of it is lost.
    let joined = segments::join(&settings.encoder, &parts, settings.finish_wait);
    recorded?;
    joined?;
    Ok(file)
}

/// The pieces of the video, one each time the recording goes on after a pause; the ones that
/// were finished are in `parts`.
fn record_parts(
    file: &Path,
    pixel: &str,
    size: (u32, u32),
    settings: &Settings<'_>,
    (stop, slot): (&AtomicBool, &Slot),
    parts: &mut Vec<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    let mut last = None;
    loop {
        let part = segments::part_path(file, parts.len());
        let recipe = Recipe {
            width: size.0,
            height: size.1,
            pixel,
            sound: settings.sound,
            quality: settings.quality,
            file: &part,
        };
        let mut child = ffmpeg::spawn(&settings.encoder, &recipe)?;
        let mut input = child.stdin.take().ok_or("the encoder has no input")?;
        let written = write_pictures(&mut input, settings, size, (stop, slot), &mut last);
        // Closing its input is what tells it that there is no more, so it closes the file.
        drop(input);
        let status = finish(&mut child, settings.finish_wait)?;
        let ended = written?;
        if !status {
            return Err("the encoder failed".into());
        }
        parts.push(part);
        if ended == Ended::Stopped || !wait_while_paused(settings, stop) {
            return Ok(());
        }
    }
}

/// Waits until the recording goes on. False if it was stopped while paused.
fn wait_while_paused(settings: &Settings<'_>, stop: &AtomicBool) -> bool {
    while (settings.paused)() {
        if stop.load(Ordering::Relaxed) || (settings.stop_asked)() {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
    !stop.load(Ordering::Relaxed) && !(settings.stop_asked)()
}

/// One picture each tick, the newest, or the one before if the screen did not change, until it
/// is stopped or paused. `last` is kept from one piece to the next, so that a screen that did
/// not change while paused still has a picture.
fn write_pictures(
    input: &mut impl Write,
    settings: &Settings<'_>,
    size: (u32, u32),
    (stop, slot): (&AtomicBool, &Slot),
    last: &mut Option<Picture>,
) -> Result<Ended, Box<dyn Error>> {
    let tick = Duration::from_secs(1) / RATE;
    let mut next = Instant::now();
    let mut packed = Vec::new();
    while !stop.load(Ordering::Relaxed) && !(settings.stop_asked)() {
        if (settings.paused)() {
            return Ok(Ended::Paused);
        }
        if let Some(picture) = slot.lock().unwrap_or_else(|gone| gone.into_inner()).take() {
            *last = Some(picture);
        }
        if let Some(picture) = last.as_ref() {
            frame(picture, settings.crop, size, &mut packed)?;
            // Fails when the encoder is gone: nothing more can be recorded.
            input.write_all(&packed)?;
        }
        next += tick;
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    Ok(Ended::Stopped)
}

/// Waits for the encoder to be done, and ends it if it takes too long. Whether it succeeded.
fn finish(child: &mut std::process::Child, wait: Duration) -> Result<bool, Box<dyn Error>> {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if started.elapsed() > wait {
            let _ = child.kill();
            let _ = child.wait();
            return Err("the encoder did not finish".into());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Which of the screens to record: the one with the name that was said, or the first.
fn pick_screen(screens: &[sysdeck_capture::Screen], name: Option<&str>) -> usize {
    name.and_then(|name| screens.iter().position(|screen| screen.name == name))
        .unwrap_or(0)
}

/// What is recorded: a screen of the compositor, by name or the first, or a window by the
/// identifier that the compositor gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Screen(Option<String>),
    Window(String),
}

/// What the compositor asked for, followed on a thread of its own: a screen with the pointer in
/// it, or a window alone.
pub fn follow(connection: Connection, target: Target) -> Source {
    Box::new(move |feeding: Feeding| {
        let Feeding { stop, slot, spec } = feeding;
        let followed = (|| -> Result<(), Box<dyn Error>> {
            let mut capturer =
                Capturer::connect(&connection)?.with_pixels(PixelChannel::from_output());
            let index = match &target {
                Target::Screen(name) => pick_screen(&capturer.screens(), name.as_deref()),
                Target::Window(_) => 0,
            };
            let mut first = true;
            let mut resizes = 0;
            loop {
                let mut feed = match &target {
                    Target::Screen(_) => capturer.open(index, true, &stop)?,
                    Target::Window(identifier) => capturer.open_window(identifier, true, &stop)?,
                };
                if first {
                    // Only fails if the recording gave up waiting for it.
                    let _ = spec.send(Ok(feed.spec()));
                    first = false;
                }
                // A screen or a window that changes its size is followed again, and what it
                // shows is fitted to the size the video has.
                loop {
                    match feed.next(&stop)? {
                        Next::Picture(picture) => {
                            resizes = 0;
                            *slot.lock().unwrap_or_else(|gone| gone.into_inner()) = Some(picture);
                        }
                        Next::Stopped => return Ok(()),
                        Next::Resized => break,
                    }
                }
                resizes += 1;
                if resizes > MOST_RESIZES {
                    return Err("the screen keeps changing its size".into());
                }
            }
        })();
        if let Err(error) = followed {
            let _ = spec.send(Err(error.to_string()));
            eprintln!("sysdeck-record: the screen is no longer followed: {error}");
        }
        stop.store(true, Ordering::Relaxed);
    })
}

#[cfg(test)]
mod tests;
