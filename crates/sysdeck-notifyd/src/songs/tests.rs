use std::collections::HashMap;

use smithay_client_toolkit::reexports::calloop::channel::{self, Channel};
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedVariant, Variant};

use super::*;

#[test]
fn a_song_is_told_with_its_title_and_who_plays_it() {
    let heard = Song {
        title: "Song".to_owned(),
        artists: "One, Two".to_owned(),
    };
    let notice = about(&heard);
    assert_eq!(notice.summary, "♪ Song");
    assert_eq!(notice.body, "One, Two");
    assert!(notice.passing);
}

fn metadata(title: &str) -> OwnedVariant {
    let fields: HashMap<&str, Variant<'_>> = HashMap::from([
        ("xesam:title", Variant::from(title)),
        ("xesam:artist", Variant::from(vec!["Band".to_owned()])),
    ]);
    OwnedVariant::try_from(Variant::from(fields)).unwrap()
}

async fn change(player: &Connection, title: &str) {
    let changed = HashMap::from([("Metadata", metadata(title))]);
    player
        .emit_signal(
            None::<&str>,
            "/org/mpris/MediaPlayer2",
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(
                "org.mpris.MediaPlayer2.Player",
                changed,
                Vec::<String>::new(),
            ),
        )
        .await
        .unwrap();
}

async fn heard(requests: &Channel<Request>) -> String {
    for _ in 0..200 {
        if let Ok(Request::Show(id, notice)) = requests.try_recv() {
            assert_eq!(id, ID);
            return notice.summary;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("nothing was told");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_new_song_is_told_once() {
    let bus = PrivateBus::start();
    let (tell, requests) = channel::channel();
    follow(bus.connect().await, tell);
    let player = bus.connect().await;
    // The thread needs a moment to be listening.
    tokio::time::sleep(Duration::from_millis(300)).await;

    change(&player, "First").await;
    change(&player, "First").await;
    change(&player, "Second").await;

    assert_eq!(heard(&requests).await, "♪ First");
    assert_eq!(heard(&requests).await, "♪ Second");
}
