//! The same calls for a thread that has no executor of its own (the threads of the bar): each
//! waits for the answer, at most as long as the call it wraps.

use std::thread;

use futures_lite::future::block_on;
use zbus::Connection;

use crate::{Error, Event, Player};

pub fn best_player() -> Result<Option<Player>, Error> {
    block_on(crate::best_player())
}

pub fn players() -> Result<Vec<Player>, Error> {
    block_on(crate::players())
}

pub fn play_pause(name: &str) -> Result<(), Error> {
    block_on(crate::play_pause(name))
}

pub fn stop(name: &str) -> Result<(), Error> {
    block_on(crate::stop(name))
}

pub fn seek(name: &str, offset_micros: i64) -> Result<(), Error> {
    block_on(crate::seek(name, offset_micros))
}

pub fn raise(name: &str) -> Result<(), Error> {
    block_on(crate::raise(name))
}

/// [`crate::follow`] on a session bus of its own, which it opens on a thread of its own.
pub fn follow_session(on: impl FnMut(Event) -> bool + Send + 'static) {
    thread::spawn(move || match block_on(Connection::session()) {
        Ok(connection) => crate::follow(connection, on),
        Err(error) => eprintln!("sysdeck-mpris: no session bus: {error}"),
    });
}
