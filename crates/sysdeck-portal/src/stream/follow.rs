//! Following the screen: each picture goes to the slot, and when the screen changes its size
//! the capture is opened again and the loop of PipeWire is told the new format.

use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};

use wayland_client::Connection;

use super::{Feeding, Message, Slot, Source, Target};
use sysdeck_capture::{Capturer, Feed, Next, PixelChannel, screen_named};

/// The most times in a row the screen may change before a picture comes: a compositor that
/// keeps refusing the buffer is not followed.
const MOST_RESIZES: u32 = 5;

/// How a follow of one buffer ended.
#[derive(Debug, PartialEq, Eq)]
enum Pumped {
    /// Told to stop, or nobody listens any more.
    Over,
    /// The screen is another size: open it again.
    Resized,
}

/// Follows the screen and puts each picture in the slot, until told to stop or it cannot.
pub fn follow(connection: &Connection, source: Source, feeding: Feeding) {
    let Feeding {
        stop,
        tell,
        slot,
        spec,
    } = feeding;
    let followed = (|| -> Result<(), Box<dyn Error>> {
        let mut capturer = Capturer::connect(connection)?.with_pixels(PixelChannel::from_output());
        let mut first = true;
        let mut resizes = 0;
        loop {
            let mut feed = match &source.target {
                Target::Screen(name) => {
                    let screen = screen_named(&capturer.screens(), name)?;
                    capturer.open(screen, source.pointer, &stop)?
                }
                Target::Window(identifier) => {
                    capturer.open_window(identifier, source.pointer, &stop)?
                }
            };
            if first {
                // Only fails if the loop gave up waiting for it.
                let _ = spec.send(Ok(feed.spec()));
                first = false;
            } else if tell.send(Message::Format(feed.spec())).is_err() {
                return Ok(());
            }
            match pump(&mut feed, &stop, &slot, &tell, &mut resizes)? {
                Pumped::Over => return Ok(()),
                Pumped::Resized => {
                    resizes += 1;
                    if resizes > MOST_RESIZES {
                        return Err("the screen keeps changing its size".into());
                    }
                }
            }
        }
    })();
    if let Err(error) = followed {
        let _ = spec.send(Err(error.to_string()));
        eprintln!("xdg-desktop-portal-sysdeck: the screen is no longer followed: {error}");
    }
    stop.store(true, Ordering::Relaxed);
    let _ = tell.send(Message::Quit);
}

/// Puts the pictures of one buffer in the slot. A picture that arrives is a screen that is
/// followed again, so the count of changes starts over.
fn pump(
    feed: &mut Feed<'_>,
    stop: &AtomicBool,
    slot: &Slot,
    tell: &pipewire::channel::Sender<Message>,
    resizes: &mut u32,
) -> Result<Pumped, Box<dyn Error>> {
    loop {
        match feed.next(stop)? {
            Next::Picture(picture) => {
                *resizes = 0;
                *slot.lock().unwrap_or_else(|gone| gone.into_inner()) = Some(picture);
                if tell.send(Message::Frame).is_err() {
                    return Ok(Pumped::Over);
                }
            }
            Next::Stopped => return Ok(Pumped::Over),
            Next::Resized => return Ok(Pumped::Resized),
        }
    }
}
