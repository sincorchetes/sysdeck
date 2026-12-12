//! A passing notice when a player (MPRIS) goes to another song.

use std::time::Duration;

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use sysdeck_mpris::{Event, Song};
use zbus::Connection;

use crate::bus::Request;
use crate::notice::{Notice, Urgency};

/// The id of the notice of songs: one takes the place of the one before.
const ID: u32 = u32::MAX;
const LASTS: Duration = Duration::from_secs(3);

/// Follows the players, telling of each new song, but not of those that were there already.
pub fn follow(connection: Connection, tell: Sender<Request>) {
    let mut told = None;
    let mut started = false;
    sysdeck_mpris::follow(connection, move |event| {
        match event {
            Event::Started => started = true,
            Event::Update {
                song: Some(song), ..
            } if started => {
                // Players say the same again when they pause.
                if told.as_ref() == Some(&song) {
                    return true;
                }
                let request = Request::Show(ID, Box::new(about(&song)));
                let sent = tell.send(request).is_ok();
                told = Some(song);
                return sent;
            }
            _ => {}
        }
        true
    });
}

fn about(song: &Song) -> Notice {
    Notice {
        app: String::new(),
        summary: format!("♪ {}", song.title),
        body: song.artists.clone(),
        urgency: Urgency::Low,
        lasts: Some(LASTS),
        level: None,
        passing: true,
        clickable: false,
    }
}

#[cfg(test)]
mod tests;
