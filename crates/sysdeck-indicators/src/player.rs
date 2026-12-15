//! The media player indicator: the player of the session that is the one to act on (the one
//! that plays, else one that is paused), read from MPRIS on the session bus. There is no icon
//! when no player is there.

use sysdeck_mpris::{Event, Status, blocking};
use tokio::sync::mpsc;

use crate::{
    state::{Playback, State},
    watcher::Server,
};

/// What the bar shows of the status of the player, nothing when there is none.
pub fn state_of(status: Option<Status>) -> Option<State> {
    status.map(|status| {
        State::Player(match status {
            Status::Playing => Playback::Playing,
            Status::Paused => Playback::Paused,
            Status::Stopped => Playback::Stopped,
        })
    })
}

/// Whether what a player said can change the icon: a new song cannot.
fn matters(event: &Event) -> bool {
    match event {
        Event::Update { status, .. } => status.is_some(),
        Event::Gone { .. } | Event::Started => true,
    }
}

fn read() -> Option<State> {
    let player = blocking::best_player().ok().flatten()?;
    state_of(Some(player.status))
}

/// Tells each change that may be another icon. It returns at once: the thread of MPRIS ends
/// by itself at the first event after nobody listens.
fn follow(events: &mpsc::Sender<()>) {
    let events = events.clone();
    blocking::follow_session(move |event| {
        if matters(&event) {
            // A full queue already has a reading coming.
            let _ = events.try_send(());
        }
        !events.is_closed()
    });
}

/// The players of the session bus.
pub const MPRIS: Server = Server { read, follow };

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon::{Tone, glyph};
    use sysdeck_mpris::Song;

    #[test]
    fn the_status_of_the_player_is_what_the_icon_shows_and_no_player_is_no_icon() {
        assert_eq!(state_of(None), None);
        for (status, playback) in [
            (Status::Playing, Playback::Playing),
            (Status::Paused, Playback::Paused),
            (Status::Stopped, Playback::Stopped),
        ] {
            assert_eq!(state_of(Some(status)), Some(State::Player(playback)));
        }
    }

    #[test]
    fn each_state_has_a_glyph_of_its_own_or_a_tone_of_its_own() {
        let icon = |playback| State::Player(playback).icon();
        assert_eq!(icon(Playback::Playing).glyph, glyph::PLAY);
        assert_eq!(icon(Playback::Playing).tone, Tone::Accent);
        assert_eq!(icon(Playback::Paused).glyph, glyph::PAUSE);
        assert_eq!(icon(Playback::Stopped).glyph, glyph::PLAY);
        assert_eq!(icon(Playback::Stopped).tone, Tone::Muted);
    }

    #[test]
    fn only_what_can_change_the_icon_is_told() {
        let song = Some(Song {
            title: "t".to_owned(),
            artists: String::new(),
        });
        let update = |status, song| Event::Update {
            player: ":1.5".to_owned(),
            status,
            song,
        };
        assert!(!matters(&update(None, song.clone())));
        assert!(matters(&update(Some(Status::Paused), song)));
        assert!(matters(&Event::Gone {
            player: ":1.5".to_owned()
        }));
        assert!(matters(&Event::Started));
    }
}
