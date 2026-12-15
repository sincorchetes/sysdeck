use super::*;

pub(crate) fn player(name: &str, status: Status) -> Player {
    Player {
        name: name.to_owned(),
        status,
        song: None,
        can_control: true,
        can_seek: true,
        can_raise: true,
        identity: String::new(),
        desktop_entry: None,
    }
}

#[test]
fn an_identity_is_one_clean_short_line() {
    assert_eq!(identity("Mu\nsic\u{1b}\u{202e} App"), "Music App");
    assert_eq!(identity(&"ñ".repeat(500)).chars().count(), NAME);
}

#[test]
fn a_desktop_entry_is_plain_or_nothing() {
    assert_eq!(
        desktop_entry("org.mozilla.firefox"),
        Some("org.mozilla.firefox".to_owned())
    );
    assert_eq!(desktop_entry("my_app-2"), Some("my_app-2".to_owned()));
    assert_eq!(desktop_entry(""), None);
    assert_eq!(desktop_entry("a/b"), None);
    assert_eq!(desktop_entry("a b"), None);
    assert_eq!(desktop_entry("../x"), None);
    assert_eq!(desktop_entry("ñ"), None);
    assert_eq!(desktop_entry("a\u{202e}"), None);
    assert!(desktop_entry(&"a".repeat(64)).is_some());
    assert_eq!(desktop_entry(&"a".repeat(65)), None);
}

#[test]
fn the_player_that_plays_wins_then_the_paused_then_the_first() {
    let all = vec![
        player(":1.1", Status::Stopped),
        player(":1.2", Status::Paused),
        player(":1.3", Status::Playing),
        player(":1.4", Status::Playing),
    ];
    assert_eq!(best(all).unwrap().name, ":1.3");
    let all = vec![
        player(":1.1", Status::Stopped),
        player(":1.2", Status::Paused),
        player(":1.5", Status::Paused),
    ];
    assert_eq!(best(all).unwrap().name, ":1.2");
    let all = vec![
        player(":1.1", Status::Stopped),
        player(":1.2", Status::Stopped),
    ];
    assert_eq!(best(all).unwrap().name, ":1.1");
    assert_eq!(best(Vec::new()), None);
}
