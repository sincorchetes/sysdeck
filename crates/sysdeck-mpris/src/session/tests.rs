use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

use sysdeck_testutil::PrivateBus;
use zbus::OwnedVariant as OwnedValue;

use super::*;
use crate::control::{act_on, players_on};

struct Root;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    #[zbus(property)]
    fn identity(&self) -> String {
        "Tester\u{202e}\n".to_owned()
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> String {
        "../evil".to_owned()
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
}

struct Music(mpsc::Sender<i64>);

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Music {
    #[zbus(property)]
    fn playback_status(&self) -> String {
        "Paused".to_owned()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        HashMap::new()
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }

    fn seek(&self, offset: i64) {
        self.0.send(offset).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_player_on_the_bus_is_read_clean_and_sought_once_clamped() {
    let bus = PrivateBus::start();
    let (heard, offsets) = mpsc::channel();
    let player = bus.connect().await;
    player.object_server().at(PATH, Root).await.unwrap();
    player.object_server().at(PATH, Music(heard)).await.unwrap();
    player
        .request_name("org.mpris.MediaPlayer2.one")
        .await
        .unwrap();
    player
        .request_name("org.mpris.MediaPlayer2.two")
        .await
        .unwrap();
    let session = Session(bus.connect().await);

    let players = players_on(&session).await.unwrap();
    assert_eq!(players.len(), 1);
    let read = &players[0];
    assert_eq!(read.name, player.unique_name().unwrap().to_string());
    assert_eq!(read.status, Status::Paused);
    assert_eq!(read.identity, "Tester");
    assert_eq!(read.desktop_entry, None);
    assert!(read.can_control && read.can_seek && read.can_raise);

    act_on(&session, &read.name, Command::Seek(i64::MAX))
        .await
        .unwrap();
    assert_eq!(offsets.recv_timeout(Duration::from_secs(3)), Ok(60_000_000));
}
