//! The pictures on their way to the encoder. The encoder can stop taking them (`ffmpeg` held
//! 3 GB and took no more once, with nothing written), and the recorder must not wait for it:
//! blocked in a write it would never see that the user asked to stop.

use std::error::Error;
use std::fmt;
use std::io::Write;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Pictures that may wait for the encoder; the newest one past that is dropped. Each is the size
/// of the screen, so this is also a bound on memory.
const WAITING: usize = 2;

/// The encoder took no picture for as long as it was given, or is gone.
#[derive(Debug)]
pub struct Stalled;

impl fmt::Display for Stalled {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("the encoder stopped taking pictures")
    }
}

impl Error for Stalled {}

/// Where the pictures go: a thread of its own writes them, so that a write that does not end
/// holds nobody but that thread.
pub struct Feed {
    sender: SyncSender<Vec<u8>>,
    writer: JoinHandle<()>,
    /// Since when the encoder has taken nothing, if it has not.
    waiting_since: Option<Instant>,
}

impl Feed {
    pub fn start(mut input: impl Write + Send + 'static) -> Self {
        let (sender, receiver) = sync_channel::<Vec<u8>>(WAITING);
        let writer = thread::spawn(move || {
            // The input is closed when this ends, which tells the encoder there is no more.
            for picture in receiver {
                if input.write_all(&picture).is_err() {
                    break;
                }
            }
        });
        Self {
            sender,
            writer,
            waiting_since: None,
        }
    }

    /// Offers a picture. What comes back is a buffer to make the next one in. An encoder that
    /// takes nothing for `patience`, or is gone, is an error.
    pub fn send(&mut self, picture: Vec<u8>, patience: Duration) -> Result<Vec<u8>, Stalled> {
        match self.sender.try_send(picture) {
            Ok(()) => {
                self.waiting_since = None;
                Ok(Vec::new())
            }
            // A picture dropped now is one the video repeats: it is a steady rate.
            Err(TrySendError::Full(picture)) => {
                let since = *self.waiting_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= patience {
                    return Err(Stalled);
                }
                Ok(picture)
            }
            Err(TrySendError::Disconnected(_)) => Err(Stalled),
        }
    }

    /// No more pictures. What is waiting is still written; the input is closed after it, and the
    /// handle is for waiting for that once the encoder is done or ended.
    pub fn finish(self) -> JoinHandle<()> {
        self.writer
    }
}

#[cfg(test)]
mod tests;
