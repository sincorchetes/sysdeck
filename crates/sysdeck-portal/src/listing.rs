//! What may be shared now: the screens and windows, kept up by a thread of its own that was
//! started before anything was asked, so that listing them never waits on the compositor while
//! other captures read from the same connection.

use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use sysdeck_capture::{Capturer, Screen, Window};
use wayland_client::Connection;

/// What there is, as of the last thing the compositor said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub screens: Vec<Screen>,
    pub windows: Vec<Window>,
}

pub struct Listing {
    latest: Arc<Mutex<Snapshot>>,
    stop: Arc<AtomicBool>,
}

fn take(capturer: &Capturer) -> Snapshot {
    Snapshot {
        screens: capturer.screens(),
        windows: capturer.windows(),
    }
}

impl Listing {
    /// Connects now, so that a compositor that does not let the program see the screen is
    /// known at the start, and keeps what it lists up to date until dropped.
    pub fn start(connection: &Connection) -> Result<Self, Box<dyn Error>> {
        let mut capturer = Capturer::connect(connection)?;
        let latest = Arc::new(Mutex::new(take(&capturer)));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, asked) = (latest.clone(), stop.clone());
        thread::spawn(move || {
            while !asked.load(Ordering::Relaxed) {
                if let Err(error) = capturer.keep_up() {
                    eprintln!(
                        "xdg-desktop-portal-sysdeck: the list of what may be shared: {error}"
                    );
                    return;
                }
                *shared.lock().unwrap_or_else(|gone| gone.into_inner()) = take(&capturer);
            }
        });
        Ok(Self { latest, stop })
    }

    pub fn now(&self) -> Snapshot {
        self.latest
            .lock()
            .unwrap_or_else(|gone| gone.into_inner())
            .clone()
    }
}

impl Drop for Listing {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
