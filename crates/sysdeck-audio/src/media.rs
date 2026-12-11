//! The media keys of the desktop, sent to the player over MPRIS: the one that is playing, else
//! one that is paused.

use std::time::Duration;

use zbus::{Connection, Proxy, fdo::DBusProxy, proxy::CacheProperties};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// More players than anyone runs: names on the bus are anybody's to take.
const MOST: usize = 16;
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    PlayPause,
    Next,
    Previous,
    Stop,
}

impl Key {
    /// From the word a key bind passes.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "play-pause" => Some(Self::PlayPause),
            "next" => Some(Self::Next),
            "previous" => Some(Self::Previous),
            "stop" => Some(Self::Stop),
            _ => None,
        }
    }

    fn method(self) -> &'static str {
        match self {
            Self::PlayPause => "PlayPause",
            Self::Next => "Next",
            Self::Previous => "Previous",
            Self::Stop => "Stop",
        }
    }
}

/// How much a player wants the key: playing before paused before anything else.
fn rank(status: &str) -> u8 {
    match status {
        "Playing" => 0,
        "Paused" => 1,
        _ => 2,
    }
}

/// One press on the session bus of the user.
pub async fn press(key: Key) -> Result<(), String> {
    let bus = Connection::session().await.map_err(|e| e.to_string())?;
    tokio::time::timeout(PATIENCE, press_on(&bus, key))
        .await
        .map_err(|_| "the player did not answer".to_owned())?
        .map_err(|e| e.to_string())
}

async fn press_on(bus: &Connection, key: Key) -> zbus::Result<()> {
    let names = DBusProxy::new(bus).await?.list_names().await?;
    let mut found: Vec<(u8, Proxy<'_>)> = Vec::new();
    let players = names.iter().filter(|name| name.starts_with(PREFIX));
    for name in players.take(MOST) {
        let player: Proxy<'_> = zbus::proxy::Builder::new(bus)
            .destination(name.to_string())
            .path(PATH)
            .interface(PLAYER)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        // One that does not say is left for last.
        let status: String = player
            .get_property("PlaybackStatus")
            .await
            .unwrap_or_default();
        found.push((rank(&status), player));
    }
    match found.into_iter().min_by_key(|(rank, _)| *rank) {
        Some((_, player)) => player.call_method(key.method(), &()).await.map(|_| ()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
