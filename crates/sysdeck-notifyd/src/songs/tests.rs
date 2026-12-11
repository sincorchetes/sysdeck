use smithay_client_toolkit::reexports::calloop::channel::{self, Channel};
use sysdeck_testutil::PrivateBus;

use super::*;

fn metadata(title: &str, artists: &[&str]) -> OwnedVariant {
    let artists: Vec<String> = artists.iter().map(ToString::to_string).collect();
    let fields: HashMap<&str, Variant<'_>> = HashMap::from([
        ("xesam:title", Variant::from(title)),
        ("xesam:artist", Variant::from(artists)),
    ]);
    OwnedVariant::try_from(Variant::from(fields)).unwrap()
}

#[test]
fn a_song_is_its_title_and_who_plays_it() {
    let heard = song(&metadata("Song", &["One", "Two"])).unwrap();
    assert_eq!(heard.title, "Song");
    assert_eq!(heard.artists, "One, Two");
    let notice = about(&heard);
    assert_eq!(notice.summary, "♪ Song");
    assert_eq!(notice.body, "One, Two");
    assert!(notice.passing);
    assert_eq!(song(&metadata("", &["One"])), None);
}

async fn change(player: &Connection, title: &str) {
    let changed = HashMap::from([("Metadata", metadata(title, &["Band"]))]);
    player
        .emit_signal(
            None::<&str>,
            "/org/mpris/MediaPlayer2",
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(PLAYER, changed, Vec::<String>::new()),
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
