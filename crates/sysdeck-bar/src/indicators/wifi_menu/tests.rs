use sysdeck_tray::Kind;

use super::*;

fn view(radio: Radio, link: Link, networks: Vec<Net>) -> View {
    View {
        radio,
        link,
        networks,
    }
}

fn ids(root: &Entry) -> Vec<i32> {
    root.children.iter().map(|e| e.id).collect()
}

fn networks() -> Vec<Net> {
    vec![
        Net::for_test("home", 80, true, true, true),
        Net::for_test("cafe", 40, false, false, false),
        Net::for_test("new", 20, true, false, false),
    ]
}

#[test]
fn the_signal_is_bars_that_grow() {
    assert_eq!(bars(0), "▂");
    assert_eq!(bars(30), "▂▄");
    assert_eq!(bars(60), "▂▄▆");
    assert_eq!(bars(100), "▂▄▆█");
}

#[test]
fn with_the_radio_on_the_menu_lists_the_networks_and_what_can_be_done() {
    let (root, pins) = build(&view(Radio::On, Link::Connected, networks()));
    assert_eq!(
        ids(&root),
        [
            RADIO_OFF,
            0,
            100,
            101,
            102,
            0,
            SCAN,
            DISCONNECT,
            0,
            OPEN_SETTINGS
        ]
    );
    assert!(matches!(pins, Pins::Networks(seen) if seen.len() == 3));
}

#[test]
fn the_connected_network_is_marked_and_there_is_no_disconnect_when_there_is_no_link() {
    let (root, _) = build(&view(Radio::On, Link::Disconnected, networks()));
    assert_eq!(root.children[2].toggle, Some(Toggle::Radio(true)));
    assert_eq!(root.children[3].toggle, Some(Toggle::Radio(false)));
    assert!(!ids(&root).contains(&DISCONNECT));
}

#[test]
fn a_network_that_needs_a_password_is_chosen_to_open_the_window_and_says_so() {
    let (root, _) = build(&view(Radio::On, Link::Disconnected, networks()));
    let by_name = |name: &str| root.children.iter().find(|e| e.label.starts_with(name));
    assert!(by_name("home").unwrap().enabled, "it has a profile");
    assert!(by_name("cafe").unwrap().enabled, "it is open");
    let new = by_name("new").unwrap();
    assert!(new.enabled, "choosing it opens the window");
    assert!(new.label.contains("password"), "{}", new.label);
}

#[test]
fn with_the_radio_off_the_menu_only_offers_to_turn_it_on() {
    let (root, pins) = build(&view(Radio::Off, Link::Disconnected, networks()));
    assert_eq!(ids(&root), [RADIO_ON, 0, OPEN_SETTINGS]);
    assert_eq!(pins, Pins::Networks(vec![]));
}

#[test]
fn a_radio_turned_off_by_a_switch_of_the_machine_cannot_be_turned_on_here() {
    let (root, _) = build(&view(Radio::Blocked, Link::Disconnected, vec![]));
    assert_eq!(root.children.len(), 3, "it and the settings");
    assert!(!root.children[0].enabled);
    assert_eq!(root.children[0].kind, Kind::Normal);
}

#[test]
fn with_no_networks_in_range_it_says_so_but_still_offers_to_look() {
    let (root, _) = build(&view(Radio::On, Link::Disconnected, vec![]));
    assert_eq!(ids(&root), [RADIO_OFF, 0, 0, 0, SCAN, 0, OPEN_SETTINGS]);
    assert!(!root.children[2].enabled);
}

#[test]
fn a_name_that_is_not_ours_is_cut_and_has_no_control_characters() {
    let long = "w".repeat(200) + "\u{1b}[2J";
    let nets = vec![Net::for_test(&long, 50, false, false, false)];
    let (root, _) = build(&view(Radio::On, Link::Disconnected, nets));
    let label = &root.children[2].label;
    assert!(!label.contains('\u{1b}'));
    assert!(label.chars().count() < 60, "{}", label.chars().count());
}

#[test]
fn an_id_that_is_no_network_seen_does_nothing() {
    let pins = Pins::Networks(vec![]);
    assert!(!click(100, &pins), "past the ones seen");
    assert!(!click(0, &pins));
    assert!(!click(-1, &pins));
    assert!(!click(100, &Pins::None), "no networks were pinned");
    assert!(!click(i32::MAX, &pins));
}
