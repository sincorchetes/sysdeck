use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    model::{Connectivity, Snapshot},
    panel::tests::{network, ready, snapshot},
};

fn render(panel: &mut WifiPanel, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    terminal.backend().buffer().clone()
}

fn rows(buffer: &Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect()
        })
        .collect()
}

fn screen(panel: &mut WifiPanel, width: u16, height: u16) -> String {
    rows(&render(panel, width, height)).join("\n")
}

/// Where `needle` starts on the screen, as column and row.
fn find(buffer: &Buffer, needle: &str) -> (u16, u16) {
    for (y, row) in rows(buffer).iter().enumerate() {
        if let Some(byte) = row.find(needle) {
            let x = row[..byte].chars().count();
            return (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
        }
    }
    panic!("{needle:?} is not on the screen");
}

fn two_networks() -> WifiPanel {
    ready(snapshot(
        true,
        LinkState::Connected,
        vec![network("home", 80, true), network("cafe", 25, false)],
    ))
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    for status in [Load::Idle, Load::Loading] {
        let mut panel = WifiPanel::new();
        panel.status = status;
        assert!(screen(&mut panel, 60, 5).contains("Looking for WiFi"));
    }
}

#[test]
fn each_way_it_can_fail_is_said_in_its_own_words() {
    let mut panel = WifiPanel::new();
    panel.status = Load::Failed(Failure::Unavailable);
    assert!(screen(&mut panel, 80, 5).contains("NetworkManager is not running"));
    panel.status = Load::Failed(Failure::Other("bus is down".into()));
    assert!(screen(&mut panel, 80, 5).contains("bus is down"));
    panel.status = Load::Ready(Snapshot::default());
    assert!(screen(&mut panel, 80, 5).contains("No WiFi interface"));
}

#[test]
fn the_interface_is_named_with_its_state_and_whether_the_radio_is_on() {
    let mut panel = two_networks();
    let buffer = render(&mut panel, 90, 8);
    assert!(rows(&buffer).join("\n").contains("wlan0  Connected"));
    let (x, y) = find(&buffer, "On");
    assert_eq!(buffer[(x, y)].fg, palette::good());

    let mut off = ready(snapshot(false, LinkState::Unavailable, vec![]));
    let buffer = render(&mut off, 90, 8);
    let (x, y) = find(&buffer, "Off");
    assert_eq!(buffer[(x, y)].fg, palette::muted());
}

#[test]
fn each_state_is_said_in_words() {
    for (state, word) in [
        (LinkState::Unavailable, "Unavailable"),
        (LinkState::Disconnected, "Not connected"),
        (LinkState::Connecting, "Connecting"),
        (LinkState::Connected, "Connected"),
    ] {
        let mut panel = ready(snapshot(true, state, vec![]));
        assert!(screen(&mut panel, 90, 6).contains(word), "{word}");
    }
}

#[test]
fn the_columns_are_titled_in_order_above_the_networks() {
    let mut panel = two_networks();
    let buffer = render(&mut panel, 100, 8);
    let (name, title_row) = find(&buffer, "Network");
    let mut at = name;
    for title in ["Security", "Saved", "Signal", "Band"] {
        let (x, y) = find(&buffer, title);
        assert_eq!(y, title_row, "{title} is on the same line");
        assert!(x > at, "{title} comes after the one before");
        at = x;
    }
    assert_eq!(buffer[(name, title_row)].fg, palette::muted());
    assert!(
        find(&buffer, "home").1 > title_row,
        "the networks are below"
    );
}

#[test]
fn the_connected_network_is_marked_and_green_and_the_cursor_row_is_highlighted() {
    let mut panel = two_networks();
    let buffer = render(&mut panel, 100, 8);
    let (x, y) = find(&buffer, "home");
    assert_eq!(buffer[(x, y)].fg, palette::good());
    assert_eq!(buffer[(x, y)].bg, palette::surface());
    let (dot, _) = find(&buffer, "\u{25cf} home");
    assert!(dot < x);
    let (cx, cy) = find(&buffer, "cafe");
    assert_eq!(buffer[(cx, cy)].fg, palette::text());
    assert_ne!(buffer[(cx, cy)].bg, palette::surface());
}

#[test]
fn the_signal_is_a_bar_a_percentage_and_a_color() {
    assert_eq!(signal(0), "\u{2591}\u{2591}\u{2591}\u{2591}\u{2591} 0%");
    assert_eq!(signal(1), "\u{2588}\u{2591}\u{2591}\u{2591}\u{2591} 1%");
    assert_eq!(signal(50), "\u{2588}\u{2588}\u{2588}\u{2591}\u{2591} 50%");
    assert_eq!(signal(100), "\u{2588}\u{2588}\u{2588}\u{2588}\u{2588} 100%");
    assert_eq!(signal_color(60), palette::good());
    assert_eq!(signal_color(59), palette::warn());
    assert_eq!(signal_color(30), palette::warn());
    assert_eq!(signal_color(29), palette::bad());
}

#[test]
fn a_frequency_belongs_to_its_band() {
    assert_eq!(band(2412), "2.4 GHz");
    assert_eq!(band(5180), "5 GHz");
    assert_eq!(band(5955), "6 GHz");
    assert_eq!(band(0), "-");
}

#[test]
fn each_security_is_named() {
    for (kind, word) in [
        (Security::Open, "Open"),
        (Security::Wep, "WEP"),
        (Security::Wpa, "WPA"),
        (Security::Wpa2, "WPA2"),
        (Security::Wpa3, "WPA3"),
        (Security::Enterprise, "Enterprise"),
    ] {
        assert_eq!(security(kind), word);
    }
}

#[test]
fn an_empty_list_says_why() {
    let mut on = ready(snapshot(true, LinkState::Disconnected, vec![]));
    assert!(screen(&mut on, 80, 8).contains("No networks found"));
    let mut off = ready(snapshot(false, LinkState::Unavailable, vec![]));
    assert!(screen(&mut off, 80, 8).contains("WiFi is off"));
}

#[test]
fn a_failed_command_is_shown_below_and_pending_work_in_the_header() {
    let mut panel = two_networks();
    panel.notice = Some("Scanning not allowed".into());
    panel.pending = 1;
    let text = screen(&mut panel, 80, 8);
    assert!(text.contains("Scanning not allowed"));
    assert!(text.contains("Working"));
}

#[test]
fn a_network_with_a_profile_is_marked_as_saved() {
    let mut saved = network("home", 80, true);
    saved.saved = Some("/p/1".into());
    let mut panel = ready(snapshot(true, LinkState::Connected, vec![saved]));
    let text = screen(&mut panel, 100, 8);
    let row = text.lines().find(|l| l.contains("home")).unwrap();
    assert!(row.contains("yes"));
    let mut other = ready(snapshot(
        true,
        LinkState::Connected,
        vec![network("cafe", 80, false)],
    ));
    let text = screen(&mut other, 100, 8);
    assert!(
        text.lines()
            .find(|l| l.contains("cafe"))
            .unwrap()
            .contains("no")
    );
}

#[test]
fn forgetting_asks_in_yellow_below_the_list() {
    let mut panel = two_networks();
    panel.forgetting = Some("home".into());
    panel.notice = Some("ignored while asking".into());
    let buffer = render(&mut panel, 80, 8);
    let (x, y) = find(&buffer, "Forget home?");
    assert_eq!((y, buffer[(x, y)].fg), (7, palette::warn()));
    assert!(!rows(&buffer).join("\n").contains("ignored"));
}

#[test]
fn the_password_box_is_drawn_over_the_panel_through_the_trait() {
    use sysdeck_panel::PanelView;
    let mut panel = two_networks();
    panel.handle_key(KeyCode::Char('j'), Focus::Work);
    panel.handle_key(KeyCode::Enter, Focus::Work);
    let mut terminal = Terminal::new(TestBackend::new(100, 14)).unwrap();
    terminal
        .draw(|f| PanelView::draw(&mut panel, f, f.area()))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let text = rows(buffer).join("\n");
    assert!(text.contains("Join cafe") && text.contains("Password"));
}

#[test]
fn the_cursor_stays_in_view_in_a_short_area() {
    let networks = (0..20)
        .map(|i| network(&format!("net{i:02}"), 50, false))
        .collect();
    let mut panel = ready(snapshot(true, LinkState::Connected, networks));
    for _ in 0..15 {
        panel.handle_key(KeyCode::Char('j'), Focus::Work);
    }
    assert!(screen(&mut panel, 80, 8).contains("net15"));
}

#[test]
fn a_long_name_is_cut_with_an_ellipsis_and_a_short_one_padded() {
    assert_eq!(fit("ab", 4), "ab  ");
    assert_eq!(fit("abcdef", 4), "ab\u{2026} ");
    assert_eq!(fit("abcd", 4), "ab\u{2026} ");
    assert_eq!(fit("abc", 4), "abc ");
}

#[test]
fn the_header_says_how_connected_the_machine_is_in_a_color_that_fits() {
    for (connectivity, words, color) in [
        (Connectivity::Full, "reachable", palette::good()),
        (
            Connectivity::Portal,
            "sign in at a web page",
            palette::warn(),
        ),
        (
            Connectivity::Limited,
            "network without internet",
            palette::warn(),
        ),
        (Connectivity::None, "no network", palette::bad()),
        (Connectivity::Unknown, "not checked", palette::muted()),
    ] {
        let mut panel = ready(Snapshot {
            connectivity,
            ..snapshot(true, LinkState::Connected, vec![network("cafe", 50, true)])
        });
        let buffer = render(&mut panel, 100, 8);
        let (x, y) = find(&buffer, words);
        assert_eq!(buffer[(x, y)].fg, color, "{words}");
    }
}

#[test]
fn the_header_says_when_this_machine_is_sharing_a_hotspot() {
    let mut panel = ready(snapshot(true, LinkState::Connected, vec![]));
    assert!(!screen(&mut panel, 100, 8).contains("Sharing a hotspot"));
    let mut sharing = ready(Snapshot {
        hotspot: true,
        ..snapshot(true, LinkState::Connected, vec![])
    });
    assert!(screen(&mut sharing, 100, 8).contains("Sharing a hotspot"));
}
