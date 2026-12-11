use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;

type Calls = Arc<Mutex<Vec<String>>>;

struct Player {
    name: &'static str,
    status: &'static str,
    calls: Calls,
}

impl Player {
    fn note(&self, method: &str) {
        let line = format!("{} {method}", self.name);
        self.calls.lock().unwrap().push(line);
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play_pause(&self) {
        self.note("PlayPause");
    }

    fn next(&self) {
        self.note("Next");
    }

    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.status.to_owned()
    }
}

/// Runs a player with each name and status, presses, and says what was called.
async fn pressed(players: &[(&'static str, &'static str)], key: Key) -> Vec<String> {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let mut servers = Vec::new();
    for (name, status) in players {
        let server = bus.connect().await;
        let player = Player {
            name,
            status,
            calls: calls.clone(),
        };
        server.object_server().at(PATH, player).await.unwrap();
        server
            .request_name(format!("{PREFIX}{name}"))
            .await
            .unwrap();
        servers.push(server);
    }
    press_on(&bus.connect().await, key).await.unwrap();
    calls.lock().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_one_that_plays_gets_the_key() {
    let players = [("a", "Stopped"), ("b", "Paused"), ("c", "Playing")];
    assert_eq!(pressed(&players, Key::PlayPause).await, ["c PlayPause"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn else_the_one_that_is_paused() {
    // Both ways round: the bus lists names in no order that matters.
    let players = [("a", "Stopped"), ("b", "Paused")];
    assert_eq!(pressed(&players, Key::Next).await, ["b Next"]);
    let players = [("a", "Paused"), ("b", "Stopped")];
    assert_eq!(pressed(&players, Key::Next).await, ["a Next"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_player_nothing_happens() {
    assert!(pressed(&[], Key::PlayPause).await.is_empty());
}

#[test]
fn each_word_is_a_key_with_its_method() {
    for (word, method) in [
        ("play-pause", "PlayPause"),
        ("next", "Next"),
        ("previous", "Previous"),
        ("stop", "Stop"),
    ] {
        assert_eq!(Key::parse(word).map(Key::method), Some(method));
    }
    assert_eq!(Key::parse("rewind"), None);
}
