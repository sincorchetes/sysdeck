//! What the media players of the session are playing, as they say it on the session bus
//! (MPRIS): their songs and whether they play. Everything a player says is untrusted, so what
//! is kept is bounded and has no control characters.
//!
//! - [`follow`] tells what the players say as it changes ([`Event`], [`Song`], [`Status`]).
//! - [`players`] reads every player once (at most 16) as a [`Player`]; [`best_player`] and
//!   [`best`] pick the one to act on: playing, else paused, else the first listed.
//! - [`play_pause`], [`stop`], [`seek`] and [`raise`] each act on ONE player, named by its
//!   unique bus name. Each reads the player again right before sending, refuses with an
//!   [`Error`] when it says it cannot, and gives up after two seconds. A seek is clamped to a
//!   minute either way.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::thread;

use futures_lite::StreamExt;
use futures_lite::future::block_on;
use futures_lite::stream;
use zbus::fdo::DBusProxy;
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedVariant, Proxy, Variant};

const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
/// The longest title or list of artists kept.
const MOST: usize = 120;
/// The most players followed at once.
const MOST_PLAYERS: usize = 16;

type Changes = (String, HashMap<String, OwnedVariant>, Vec<String>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Song {
    pub title: String,
    pub artists: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// What a player said changed: its song, its state, or both. `player` is its unique name.
    Update {
        player: String,
        status: Option<Status>,
        song: Option<Song>,
    },
    /// A player left.
    Gone { player: String },
    /// What came before this was already there when the following began; what comes after
    /// happened since.
    Started,
}

/// Tells what the players say, those already there first, on a thread of its own, until `on`
/// says false.
pub fn follow(connection: Connection, on: impl FnMut(Event) -> bool + Send + 'static) {
    thread::spawn(move || {
        if let Err(error) = block_on(listen(&connection, on)) {
            eprintln!("sysdeck-mpris: players are not followed: {error}");
        }
    });
}

async fn listen(connection: &Connection, mut on: impl FnMut(Event) -> bool) -> zbus::Result<()> {
    let properties = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .path(PATH)
        .build()?;
    let owners = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .build()?;
    // Both are listened to before the players that are there are asked, to miss nothing.
    let properties = MessageStream::for_match_rule(properties, connection, None).await?;
    let owners = MessageStream::for_match_rule(owners, connection, None).await?;
    for event in present(connection).await {
        if !on(event) {
            return Ok(());
        }
    }
    if !on(Event::Started) {
        return Ok(());
    }
    let mut messages = stream::or(properties, owners);
    while let Some(message) = messages.next().await {
        if let Some(event) = message.ok().as_ref().and_then(event_of)
            && !on(event)
        {
            break;
        }
    }
    Ok(())
}

fn event_of(message: &Message) -> Option<Event> {
    let header = message.header();
    match header.member()?.as_str() {
        "PropertiesChanged" => {
            let player = header.sender()?.to_string();
            let (interface, changed, _) = message.body().deserialize::<Changes>().ok()?;
            if interface != PLAYER {
                return None;
            }
            let status = changed.get("PlaybackStatus").and_then(status);
            let song = changed.get("Metadata").and_then(song);
            (status.is_some() || song.is_some()).then_some(Event::Update {
                player,
                status,
                song,
            })
        }
        "NameOwnerChanged" => {
            let (name, old, new) = message
                .body()
                .deserialize::<(String, String, String)>()
                .ok()?;
            (name.starts_with(PREFIX) && new.is_empty() && !old.is_empty())
                .then_some(Event::Gone { player: old })
        }
        _ => None,
    }
}

/// The players already on the bus, as if they had just said what they say.
async fn present(connection: &Connection) -> Vec<Event> {
    let Ok(bus) = DBusProxy::new(connection).await else {
        return Vec::new();
    };
    let names = bus.list_names().await.unwrap_or_default();
    let mut events = Vec::new();
    let players = names.iter().filter(|name| name.starts_with(PREFIX));
    for name in players.take(MOST_PLAYERS) {
        let Ok(owner) = bus.get_name_owner(name.as_ref()).await else {
            continue;
        };
        let Ok(player) = Proxy::new(connection, name.as_str(), PATH, PLAYER).await else {
            continue;
        };
        let status = player.get_property::<String>("PlaybackStatus").await;
        let metadata = player.get_property::<OwnedVariant>("Metadata").await;
        events.push(Event::Update {
            player: owner.to_string(),
            status: status.ok().as_deref().and_then(status_named),
            song: metadata.ok().as_ref().and_then(song),
        });
    }
    events
}

fn status(value: &OwnedVariant) -> Option<Status> {
    match &**value {
        Variant::Str(text) => status_named(text),
        _ => None,
    }
}

fn status_named(text: &str) -> Option<Status> {
    match text {
        "Playing" => Some(Status::Playing),
        "Paused" => Some(Status::Paused),
        "Stopped" => Some(Status::Stopped),
        _ => None,
    }
}

/// The title and who plays it, from the `Metadata` of a player. `None` with no title.
pub fn song(metadata: &OwnedVariant) -> Option<Song> {
    let fields = HashMap::<String, OwnedVariant>::try_from(metadata.try_clone().ok()?).ok()?;
    let title = match fields.get("xesam:title").map(|v| &**v) {
        Some(Variant::Str(title)) => clean(title),
        _ => return None,
    };
    let artists = fields
        .get("xesam:artist")
        .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default();
    (!title.is_empty()).then(|| Song {
        title,
        artists: clean(&artists.join(", ")),
    })
}

/// One line, no control characters nor the marks that turn text around, and not without end.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(MOST)
        .collect()
}

pub mod blocking;
mod control;
mod player;
mod session;

pub use control::Error;
pub use player::{Player, best};
pub use session::{best_player, play_pause, players, raise, seek, stop};

#[cfg(test)]
mod tests;
