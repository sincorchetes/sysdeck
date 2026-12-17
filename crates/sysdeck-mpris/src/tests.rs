use std::sync::mpsc;
use std::time::Duration;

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
    assert_eq!(song(&metadata("", &["One"])), None);
}

#[test]
fn what_a_player_says_is_made_safe_and_short() {
    let heard = song(&metadata("a\nb\u{1b}[31m\u{202e}c", &["x\ty"])).unwrap();
    assert_eq!(heard.title, "ab[31mc");
    assert_eq!(heard.artists, "xy");
    let long = "ñ".repeat(500);
    assert_eq!(
        song(&metadata(&long, &[])).unwrap().title.chars().count(),
        MOST
    );
}

#[test]
fn the_states_are_known_by_their_names() {
    assert_eq!(status_named("Playing"), Some(Status::Playing));
    assert_eq!(status_named("Paused"), Some(Status::Paused));
    assert_eq!(status_named("Stopped"), Some(Status::Stopped));
    assert_eq!(status_named("playing"), None);
}

async fn say(player: &Connection, changed: HashMap<&str, OwnedVariant>) {
    player
        .emit_signal(
            None::<&str>,
            PATH,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(PLAYER, changed, Vec::<String>::new()),
        )
        .await
        .unwrap();
}

fn text(value: &str) -> OwnedVariant {
    OwnedVariant::try_from(Variant::from(value)).unwrap()
}

struct Playing;

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Playing {
    #[zbus(property)]
    fn playback_status(&self) -> String {
        "Playing".to_owned()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        HashMap::from([("xesam:title".to_owned(), text("Already"))])
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_player_that_was_already_there_is_told_before_the_start_and_only_players_leave() {
    let bus = PrivateBus::start();
    let player = bus.connect().await;
    player.object_server().at(PATH, Playing).await.unwrap();
    player
        .request_name("org.mpris.MediaPlayer2.early")
        .await
        .unwrap();
    let (told, events) = mpsc::channel();
    follow(bus.connect().await, move |event| told.send(event).is_ok());

    let next = || events.recv_timeout(Duration::from_secs(3)).unwrap();
    let Event::Update {
        player: who,
        status,
        song,
    } = next()
    else {
        panic!("no update");
    };
    assert_eq!(status, Some(Status::Playing));
    assert_eq!(song.map(|s| s.title), Some("Already".to_owned()));
    assert_eq!(next(), Event::Started);

    // A program that is no player leaving says nothing; a player leaving does.
    let other = bus.connect().await;
    other.graceful_shutdown().await;
    assert!(events.recv_timeout(Duration::from_millis(500)).is_err());
    player.graceful_shutdown().await;
    assert_eq!(next(), Event::Gone { player: who });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_player_is_followed_while_it_plays_and_until_it_leaves() {
    let bus = PrivateBus::start();
    let (told, events) = mpsc::channel();
    follow(bus.connect().await, move |event| told.send(event).is_ok());
    let player = bus.connect().await;
    // The thread tells `Started` once it listens and has found nobody: waiting for it, and not
    // for a guess of time, keeps the test from racing the thread on a busy machine.
    let next = || events.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(next(), Event::Started);
    // As a real player has, which is how its leaving is known.
    player
        .request_name("org.mpris.MediaPlayer2.test")
        .await
        .unwrap();

    say(
        &player,
        HashMap::from([("Metadata", metadata("First", &["Band"]))]),
    )
    .await;
    say(
        &player,
        HashMap::from([("PlaybackStatus", text("Playing"))]),
    )
    .await;
    say(&player, HashMap::from([("Volume", text("loud"))])).await;

    let Event::Update {
        player: who,
        status,
        song,
    } = next()
    else {
        panic!("no update");
    };
    assert_eq!(status, None);
    assert_eq!(song.map(|s| s.title), Some("First".to_owned()));
    let Event::Update { status, song, .. } = next() else {
        panic!("no update");
    };
    assert_eq!((status, song), (Some(Status::Playing), None));
    // What is not about the song or the state is not told.
    assert!(events.recv_timeout(Duration::from_millis(300)).is_err());

    player.graceful_shutdown().await;
    assert_eq!(next(), Event::Gone { player: who });
}
