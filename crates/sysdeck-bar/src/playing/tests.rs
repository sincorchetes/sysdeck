use super::*;

fn said(player: &str, status: Option<Status>, title: Option<&str>) -> Event {
    Event::Update {
        player: player.to_owned(),
        status,
        song: title.map(|title| Song {
            title: title.to_owned(),
            artists: "Band".to_owned(),
        }),
    }
}

#[test]
fn only_what_plays_is_shown() {
    let mut playing = Playing::default();
    assert_eq!(playing.text(), None);
    // A song with no word that it plays is not shown.
    assert!(!playing.apply(said(":1", None, Some("One"))));
    assert!(playing.apply(said(":1", Some(Status::Playing), None)));
    assert_eq!(playing.text(), Some("♪ One — Band".to_owned()));
    assert!(playing.apply(said(":1", Some(Status::Paused), None)));
    assert_eq!(playing.text(), None);
}

#[test]
fn what_is_playing_is_told_when_it_changes_and_when_all_is_known() {
    let mut playing = Playing::default();
    let mut told: Vec<Option<String>> = Vec::new();
    let mut say = |playing: &mut Playing, event| {
        step(playing, event, |text| {
            told.push(text);
            true
        })
    };
    // Nothing changed: nothing is told. The end of what was there is, once.
    assert!(say(&mut playing, said(":1", None, Some("One"))));
    assert!(say(&mut playing, Event::Started));
    assert!(say(&mut playing, said(":1", Some(Status::Playing), None)));
    assert_eq!(told, [None, Some("♪ One — Band".to_owned())], "{told:?}");
    // Nobody listens any more.
    let gone = Event::Gone {
        player: ":1".to_owned(),
    };
    assert!(!step(&mut playing, gone, |_| false));
}

#[test]
fn a_song_with_no_artists_is_only_its_title() {
    let mut playing = Playing::default();
    let song = Song {
        title: "Alone".to_owned(),
        artists: String::new(),
    };
    playing.apply(Event::Update {
        player: ":1".to_owned(),
        status: Some(Status::Playing),
        song: Some(song),
    });
    assert_eq!(playing.text(), Some("♪ Alone".to_owned()));
}

#[test]
fn of_several_players_the_one_that_spoke_last_among_those_that_play() {
    let mut playing = Playing::default();
    playing.apply(said(":1", Some(Status::Playing), Some("First")));
    playing.apply(said(":2", Some(Status::Playing), Some("Second")));
    assert_eq!(playing.text(), Some("♪ Second — Band".to_owned()));
    // The second stops and the first is what plays.
    assert!(playing.apply(said(":2", Some(Status::Stopped), None)));
    assert_eq!(playing.text(), Some("♪ First — Band".to_owned()));
    // The first changes its song while playing.
    assert!(playing.apply(said(":1", None, Some("Next"))));
    assert_eq!(playing.text(), Some("♪ Next — Band".to_owned()));
}

#[test]
fn a_player_that_leaves_is_forgotten_and_there_are_never_too_many() {
    let mut playing = Playing::default();
    playing.apply(said(":1", Some(Status::Playing), Some("One")));
    assert!(playing.apply(Event::Gone {
        player: ":1".to_owned()
    }));
    assert_eq!(playing.text(), None);
    assert!(!playing.apply(Event::Started));
    for number in 0..MOST + 5 {
        playing.apply(said(&format!(":{number}"), Some(Status::Paused), None));
    }
    assert_eq!(playing.players.len(), MOST);
}
