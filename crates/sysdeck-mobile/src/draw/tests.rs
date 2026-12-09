use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    model::{LinkState, Lock},
    panel::tests::{modem, press, profile, ready},
};

fn screen(panel: &mut MobilePanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn panel() -> MobilePanel {
    let mut connected = modem("EC25", LinkState::Connected, Lock::None);
    connected.addresses = vec!["10.64.0.2/24".into()];
    let locked = modem("EG06", LinkState::Disconnected, Lock::Pin);
    let mut orange = profile("Orange");
    orange.gsm.apn = "orange.es".into();
    orange.gsm.home_only = true;
    ready(vec![connected, locked], vec![orange, profile("Plain")])
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    for status in [Load::Idle, Load::Loading] {
        let mut panel = MobilePanel::new();
        panel.status = status;
        assert!(screen(&mut panel, 60, 5).contains("Looking for modems"));
    }
}

#[test]
fn each_way_it_can_fail_is_said_and_nothing_at_all_says_how_to_start() {
    let mut panel = MobilePanel::new();
    panel.status = Load::Failed(Failure::Unavailable);
    assert!(screen(&mut panel, 100, 5).contains("NetworkManager is not running"));
    panel.status = Load::Failed(Failure::Other("bus is down".into()));
    assert!(screen(&mut panel, 100, 5).contains("bus is down"));
    let mut empty = ready(vec![], vec![]);
    assert!(screen(&mut empty, 100, 5).contains("press n to make a profile"));
}

#[test]
fn the_modems_show_their_state_operator_network_signal_sim_and_address() {
    let text = screen(&mut panel(), 140, 20);
    for part in [
        "Modem",
        "State",
        "Operator",
        "Signal",
        "SIM",
        "EC25",
        "Connected",
        "Orange",
        "4G",
        "70%",
        "ready",
        "10.64.0.2/24",
        "EG06",
        "wants PIN",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
}

#[test]
fn the_profiles_show_their_apn_user_and_roaming() {
    let text = screen(&mut panel(), 140, 20);
    for part in [
        "Profile",
        "APN",
        "Roaming",
        "Orange",
        "orange.es",
        "not allowed",
        "Plain",
        "allowed",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
}

#[test]
fn with_no_modem_the_list_says_why_and_still_shows_the_profiles() {
    let mut panel = ready(vec![], vec![profile("Plain")]);
    let text = screen(&mut panel, 140, 16);
    assert!(text.contains("No modems found") && text.contains("Plain"));
}

#[test]
fn the_detail_follows_the_cursor_and_never_shows_a_secret() {
    let mut panel = panel();
    assert!(screen(&mut panel, 140, 20).contains("10.64.0.2/24"));
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char('j')]);
    let text = screen(&mut panel, 140, 20);
    assert!(text.contains("kept in the profile, never shown") && text.contains("default"));
}

#[test]
fn the_line_below_asks_or_says_what_failed_or_that_it_is_working() {
    let mut panel = panel();
    panel.pending = 1;
    assert!(screen(&mut panel, 140, 20).contains("Working..."));
    panel.notice = Some("denied".into());
    assert!(screen(&mut panel, 140, 20).contains("denied"));
    panel.notice = None;
    panel.pending = 0;
    press(
        &mut panel,
        &[KeyCode::Char('j'), KeyCode::Char('j'), KeyCode::Char('x')],
    );
    assert!(screen(&mut panel, 140, 20).contains("Delete Orange with its password and PIN?"));
}

#[test]
fn names_from_the_modem_never_bring_control_characters_to_the_screen() {
    let mut weird = modem("a\u{1b}[31mb", LinkState::Connected, Lock::None);
    weird.name = crate::model::clean("a\u{1b}[31mb");
    let mut panel = ready(vec![weird], vec![]);
    let text = screen(&mut panel, 140, 12);
    assert!(!text.contains('\u{1b}') && text.contains("a?[31mb"));
}

#[test]
fn a_click_on_a_row_moves_to_it_whatever_the_headings_between_the_rows() {
    let mut panel = panel();
    let mut terminal = Terminal::new(TestBackend::new(140, 20)).unwrap();
    sysdeck_panel::click::clear();
    terminal.draw(|f| draw(&mut panel, f, f.area())).unwrap();
    let regions = sysdeck_panel::click::take();

    let keys: Vec<Vec<KeyCode>> = regions.iter().map(|r| r.keys.clone()).collect();
    // Two modems and two profiles: the cursor is on the first modem.
    assert_eq!(keys.len(), 4, "{keys:?}");
    assert_eq!(keys[0], [KeyCode::Enter], "the chosen row presses Enter");
    assert_eq!(keys[1], [KeyCode::Down], "the second modem is one row down");
    assert_eq!(
        keys[3],
        [KeyCode::Down, KeyCode::Down, KeyCode::Down],
        "the second profile is three rows down, the heading in between is no row"
    );
    assert!(
        regions[2].area.y - regions[1].area.y > 1,
        "and it is drawn further down because of the heading and the gap"
    );
}
