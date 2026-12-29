//! A program that is not one, for the tests: it writes what the test sends, hears what the window
//! says, and says what size it was started with.

use std::io::{self, Read};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use sysdeck_terminal::host::{Session, Size, Spawned, Spawner};

/// What the program writes, which the test gives.
pub struct Fed {
    pub from: Receiver<Vec<u8>>,
    pub left: Vec<u8>,
}

impl Read for Fed {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.left.is_empty() {
            let Ok(bytes) = self.from.recv() else {
                return Ok(0);
            };
            self.left = bytes;
        }
        let taken = self.left.len().min(into.len());
        into[..taken].copy_from_slice(&self.left[..taken]);
        self.left.drain(..taken);
        Ok(taken)
    }
}

/// What was written to the program and the sizes it was told.
#[derive(Default)]
pub struct Heard {
    pub written: Vec<u8>,
    pub sizes: Vec<Size>,
}

pub struct Typed(pub Arc<Mutex<Heard>>);

impl Session for Typed {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.lock().unwrap().written.extend_from_slice(bytes);
        Ok(())
    }

    fn resize(&mut self, size: Size) -> io::Result<()> {
        self.0.lock().unwrap().sizes.push(size);
        Ok(())
    }
}

pub struct Fake {
    pub feed: Mutex<Option<Receiver<Vec<u8>>>>,
    pub heard: Arc<Mutex<Heard>>,
    pub started: Mutex<Vec<Size>>,
}

impl Fake {
    /// The program, what the test sends it to write, and what it heard.
    pub fn new() -> (Arc<Self>, Sender<Vec<u8>>, Arc<Mutex<Heard>>) {
        let (send, feed) = channel();
        let heard = Arc::new(Mutex::new(Heard::default()));
        let fake = Arc::new(Self {
            feed: Mutex::new(Some(feed)),
            heard: Arc::clone(&heard),
            started: Mutex::new(Vec::new()),
        });
        (fake, send, heard)
    }
}

/// A `Spawner` that is shared, so that the test can look at it once the window has it.
pub struct Shared(pub Arc<Fake>);

impl Spawner for Shared {
    fn spawn(&self, size: Size, _: Option<&std::path::Path>) -> io::Result<Spawned> {
        self.0.started.lock().unwrap().push(size);
        let feed = self.0.feed.lock().unwrap().take();
        let feed = feed.ok_or_else(|| io::Error::other("started twice"))?;
        Ok(Spawned {
            session: Box::new(Typed(Arc::clone(&self.0.heard))),
            output: Box::new(Fed {
                from: feed,
                left: Vec::new(),
            }),
        })
    }
}

/// A program that cannot be started.
pub struct Fails;

impl Spawner for Fails {
    fn spawn(&self, _: Size, _: Option<&std::path::Path>) -> io::Result<Spawned> {
        Err(io::Error::other("no such program"))
    }
}
