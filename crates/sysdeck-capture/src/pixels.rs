//! The pixels the compositor sends through the side channel (`sysdeck-pixels`) for the buffers
//! that this program cannot read itself. One thread reads the channel and keeps the newest
//! picture of each buffer; whoever waits for one is woken. The channel is shared by every
//! capture of the connection, so it is cloned, not opened again.

use std::collections::HashMap;
use std::env;
use std::error::Error;
use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use rustix::fs::{FileType, fstat};
use sysdeck_pixels::{Command, Header, read_picture};

/// What the compositor sets in the environment of a program whose output is the channel.
const SWITCH: &str = "SYSDECK_WM_PIXELS";

/// The pictures kept at once, one for each buffer that waits: more is a channel gone wrong.
const MOST_KEPT: usize = 32;

/// How often a wait looks at whether it was stopped.
const LOOK_AGAIN: Duration = Duration::from_millis(100);

/// The longest a picture is waited for after the compositor said it was ready.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Inbox {
    kept: HashMap<u32, (Header, Vec<u8>)>,
    /// Why nothing more will come, once the channel is over.
    closed: Option<String>,
}

struct Shared {
    writer: Mutex<UnixStream>,
    inbox: Mutex<Inbox>,
    arrived: Condvar,
}

#[derive(Clone)]
pub struct PixelChannel(Arc<Shared>);

/// What a wait ended with.
pub enum Waited {
    Picture(Header, Vec<u8>),
    Stopped,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A thread that panicked leaves nothing half done here: the data is still usable.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl PixelChannel {
    /// The channel the compositor gave as the output of this program, if it did: the switch of
    /// the environment says so, since the output of a program can be anything else, a journal
    /// that is a socket too.
    ///
    /// Taken once, the first time it is asked, and shared after that: a second channel on the
    /// same socket would take half of the pictures.
    pub fn from_output() -> Option<Self> {
        static CHANNEL: OnceLock<Option<PixelChannel>> = OnceLock::new();
        CHANNEL.get_or_init(Self::adopt_output).clone()
    }

    fn adopt_output() -> Option<Self> {
        let output = io::stdout().as_fd().try_clone_to_owned().ok()?;
        Self::adopt(env::var(SWITCH).ok().as_deref(), output)
    }

    /// `output` as the channel, if `switch` says it is one and it is a socket.
    fn adopt(switch: Option<&str>, output: OwnedFd) -> Option<Self> {
        if switch != Some("1") {
            return None;
        }
        let stat = fstat(&output).ok()?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::Socket {
            return None;
        }
        Self::new(UnixStream::from(output)).ok()
    }

    pub fn new(stream: UnixStream) -> io::Result<Self> {
        let mut reader = stream.try_clone()?;
        let shared = Arc::new(Shared {
            writer: Mutex::new(stream),
            inbox: Mutex::new(Inbox::default()),
            arrived: Condvar::new(),
        });
        let inbox = Arc::clone(&shared);
        thread::spawn(move || {
            let why = loop {
                match read_picture(&mut reader) {
                    Ok(Some((header, pixels))) => inbox.keep(header, pixels),
                    Ok(None) => break "the compositor closed the channel of pixels".to_owned(),
                    Err(error) => break format!("the channel of pixels failed: {error}"),
                }
            };
            locked(&inbox.inbox).closed.get_or_insert(why);
            inbox.arrived.notify_all();
        });
        Ok(Self(shared))
    }

    pub fn want(&self, buffer: u32) -> io::Result<()> {
        self.send(Command::Want(buffer))
    }

    pub fn forget(&self, buffer: u32) {
        let _ = self.send(Command::Drop(buffer));
        locked(&self.0.inbox).kept.remove(&buffer);
    }

    fn send(&self, command: Command) -> io::Result<()> {
        locked(&self.0.writer).write_all(&command.to_bytes())
    }

    /// The next picture drawn into `buffer`: it waits for it, a moment at most, and gives up
    /// when `stop` is set.
    pub fn take(&self, buffer: u32, stop: &AtomicBool) -> Result<Waited, Box<dyn Error>> {
        let until = Instant::now() + LONGEST_WAIT;
        let mut inbox = locked(&self.0.inbox);
        loop {
            if let Some((header, pixels)) = inbox.kept.remove(&buffer) {
                return Ok(Waited::Picture(header, pixels));
            }
            if let Some(why) = &inbox.closed {
                return Err(why.clone().into());
            }
            if stop.load(Ordering::Relaxed) {
                return Ok(Waited::Stopped);
            }
            if Instant::now() >= until {
                return Err("the compositor did not give the pixels of the picture".into());
            }
            inbox = self
                .0
                .arrived
                .wait_timeout(inbox, LOOK_AGAIN)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
    }
}

impl Shared {
    fn keep(&self, header: Header, pixels: Vec<u8>) {
        let mut inbox = locked(&self.inbox);
        if inbox.kept.len() >= MOST_KEPT && !inbox.kept.contains_key(&header.buffer) {
            inbox
                .closed
                .get_or_insert("the channel of pixels gave too many pictures".into());
        } else {
            inbox.kept.insert(header.buffer, (header, pixels));
        }
        drop(inbox);
        self.arrived.notify_all();
    }
}

#[cfg(test)]
mod tests;
