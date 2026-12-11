//! A passing notice when a player (MPRIS) goes to another song.

use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use futures_lite::StreamExt;
use futures_lite::future::block_on;
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Variant};

use crate::bus::Request;
use crate::notice::{Notice, Urgency, clean};

const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// The id of the notice of songs: one takes the place of the one before.
const ID: u32 = u32::MAX;
const LASTS: Duration = Duration::from_secs(3);
const MOST: usize = 120;

type Changes = (String, HashMap<String, OwnedVariant>, Vec<String>);

/// Follows the players on a thread of its own.
pub fn follow(connection: Connection, tell: Sender<Request>) {
    thread::spawn(move || {
        if let Err(error) = block_on(listen(&connection, &tell)) {
            eprintln!("sysdeck-notifyd: songs are not told: {error}");
        }
    });
}

async fn listen(connection: &Connection, tell: &Sender<Request>) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .path("/org/mpris/MediaPlayer2")
        .build()?;
    let mut changes = MessageStream::for_match_rule(rule, connection, None).await?;
    let mut told = None;
    while let Some(message) = changes.next().await {
        let Ok((interface, changed, _)) = message?.body().deserialize::<Changes>() else {
            continue;
        };
        let metadata = changed.get("Metadata").filter(|_| interface == PLAYER);
        let Some(song) = metadata.and_then(song) else {
            continue;
        };
        // Players say the same again when they pause.
        if told.as_ref() == Some(&song) {
            continue;
        }
        let request = Request::Show(ID, Box::new(about(&song)));
        if tell.send(request).is_err() {
            break;
        }
        told = Some(song);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Song {
    title: String,
    artists: String,
}

/// The title and who plays it, from the `Metadata` of a player. `None` with no title.
fn song(metadata: &OwnedVariant) -> Option<Song> {
    let fields = HashMap::<String, OwnedVariant>::try_from(metadata.try_clone().ok()?).ok()?;
    let title = match fields.get("xesam:title").map(|v| &**v) {
        Some(Variant::Str(title)) => clean(title, MOST),
        _ => return None,
    };
    let artists = fields
        .get("xesam:artist")
        .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default();
    (!title.is_empty()).then(|| Song {
        title,
        artists: clean(&artists.join(", "), MOST),
    })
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
