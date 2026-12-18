//! One piece of a video: an encoder is started, given pictures until the piece ends, and waited
//! for. The encoder may stop taking pictures; see [`crate::feed`].

use std::error::Error;
use std::mem;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use sysdeck_capture::Picture;

use crate::feed::{Feed, Stalled};
use crate::ffmpeg::{self, RATE, Recipe};
use crate::frames::frame;
use crate::said;
use crate::session::{Ended, Settings, Slot};

/// The encoder is started, given pictures until the piece ends, and waited for.
pub fn encode(
    recipe: &Recipe<'_>,
    settings: &Settings<'_>,
    size: (u32, u32),
    (stop, slot): (&AtomicBool, &Slot),
    last: &mut Option<Picture>,
) -> Result<Ended, Box<dyn Error>> {
    // `ffmpeg -n` leaves a file that is there alone but ends well, so it is not left to it.
    if recipe.file.exists() {
        return Err("the file to record to is already there".into());
    }
    // An encoder that is given no picture may never finish (with sound it waits for the first
    // one), so none is started for a piece that is already over.
    if !first_picture(settings, (stop, slot), last) {
        return Ok(Ended::Nothing);
    }
    let mut child = ffmpeg::spawn(&settings.encoder, recipe)?;
    let input = child.stdin.take().ok_or("the encoder has no input")?;
    // What it says is read while it works, or it could block on a pipe that is full.
    let words = child
        .stderr
        .take()
        .map(|stderr| thread::spawn(move || said::tail(stderr)));
    let mut feed = Feed::start(input);
    let written = write_pictures(&mut feed, settings, size, (stop, slot), last);
    // Closing its input is what tells it that there is no more, so it closes the file.
    let writer = feed.finish();
    // One that took nothing for a while is stuck and does not finish by itself.
    if written.as_ref().is_err_and(|error| error.is::<Stalled>()) {
        let _ = child.kill();
    }
    let status = finish(&mut child, settings.finish_wait);
    // The writer is not left blocked on an encoder that is still there.
    if status.is_err() {
        let _ = child.kill();
    }
    let _ = writer.join();
    // Its pipe is closed now that it is gone, so what it said is all there.
    let said = words
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    let ended = written.map_err(|error| said::explained(&error.to_string(), &said))?;
    if !status? {
        return Err(said::explained("the encoder failed", &said).into());
    }
    Ok(ended)
}

/// One picture each tick, the newest, or the one before if the screen did not change, until it
/// is stopped or paused. `last` is kept from one piece to the next, so that a screen that did
/// not change while paused still has a picture.
fn write_pictures(
    feed: &mut Feed,
    settings: &Settings<'_>,
    size: (u32, u32),
    (stop, slot): (&AtomicBool, &Slot),
    last: &mut Option<Picture>,
) -> Result<Ended, Box<dyn Error>> {
    let tick = Duration::from_secs(1) / RATE;
    let mut next = Instant::now();
    let mut packed = Vec::new();
    loop {
        take_newest(slot, last);
        if let Some(picture) = last.as_ref() {
            frame(picture, settings.crop, size, &mut packed)?;
            // Fails when the encoder is gone or stuck: nothing more can be recorded.
            packed = feed.send(mem::take(&mut packed), settings.stall_wait)?;
        }
        // Looked at after a picture is sent, so that every piece has at least one.
        if stop.load(Ordering::Relaxed) || (settings.stop_asked)() {
            return Ok(Ended::Stopped);
        }
        if (settings.paused)() {
            return Ok(Ended::Paused);
        }
        next += tick;
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

fn take_newest(slot: &Slot, last: &mut Option<Picture>) {
    if let Some(picture) = slot.lock().unwrap_or_else(|gone| gone.into_inner()).take() {
        *last = Some(picture);
    }
}

/// Waits until there is a picture to start the piece with. False if it is stopped or paused
/// before, and then there is nothing to record.
fn first_picture(
    settings: &Settings<'_>,
    (stop, slot): (&AtomicBool, &Slot),
    last: &mut Option<Picture>,
) -> bool {
    loop {
        if stop.load(Ordering::Relaxed) || (settings.stop_asked)() || (settings.paused)() {
            return false;
        }
        take_newest(slot, last);
        if last.is_some() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Waits for the encoder to be done, and ends it if it takes too long. Whether it succeeded.
fn finish(child: &mut Child, wait: Duration) -> Result<bool, Box<dyn Error>> {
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
