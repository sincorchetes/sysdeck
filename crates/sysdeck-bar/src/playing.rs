//! What is playing, from the players of the session (`sysdeck-mpris`): the song of the one
//! that started playing last, and nothing while none plays. The player runs on a thread of its
//! own so the bar never waits for it.

use std::thread;

use futures_lite::future::block_on;
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use sysdeck_mpris::{Event, Song, Status};
use zbus::Connection;

/// The most players kept.
const MOST: usize = 16;

struct Player {
    name: String,
    status: Status,
    song: Option<Song>,
}

/// The players, the one that spoke last at the end.
#[derive(Default)]
pub struct Playing {
    players: Vec<Player>,
}

impl Playing {
    /// Takes what a player said. True if what is shown changed.
    pub fn apply(&mut self, event: Event) -> bool {
        let before = self.text();
        match event {
            Event::Update {
                player,
                status,
                song,
            } => self.update(player, status, song),
            Event::Gone { player } => self.players.retain(|p| p.name != player),
            Event::Started => {}
        }
        self.text() != before
    }

    fn update(&mut self, name: String, status: Option<Status>, song: Option<Song>) {
        let at = self.players.iter().position(|p| p.name == name);
        let mut player = match at {
            Some(at) => self.players.remove(at),
            None => Player {
                name,
                status: Status::Stopped,
                song: None,
            },
        };
        player.status = status.unwrap_or(player.status);
        player.song = song.or(player.song);
        self.players.push(player);
        let excess = self.players.len().saturating_sub(MOST);
        self.players.drain(..excess);
    }

    /// `♪ Song — Artists` of the player that spoke last among those that play.
    pub fn text(&self) -> Option<String> {
        let playing = self
            .players
            .iter()
            .rev()
            .find(|p| p.status == Status::Playing)?;
        let song = playing.song.as_ref()?;
        Some(if song.artists.is_empty() {
            format!("♪ {}", song.title)
        } else {
            format!("♪ {} — {}", song.title, song.artists)
        })
    }
}

/// Sends what is playing whenever it changes, until nobody listens.
pub fn follow(tell: Sender<Option<String>>) {
    thread::spawn(move || {
        let bus = match block_on(Connection::session()) {
            Ok(bus) => bus,
            Err(error) => return eprintln!("sysdeck-bar: no song shown: {error}"),
        };
        let mut playing = Playing::default();
        sysdeck_mpris::follow(bus, move |event| {
            step(&mut playing, event, |text| tell.send(text).is_ok())
        });
    });
}

/// Takes what a player said and tells what is playing if that changed, or if all that was
/// there already is now known. False once nobody listens.
fn step(playing: &mut Playing, event: Event, mut send: impl FnMut(Option<String>) -> bool) -> bool {
    let started = matches!(event, Event::Started);
    let changed = playing.apply(event) || started;
    !changed || send(playing.text())
}

#[cfg(test)]
mod tests;
