use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    model::{Pinned, Snapshot, tests::vpn},
    panel::tests::ready,
};

fn render(panel: &mut VpnPanel, width: u16, height: u16) -> Buffer {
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

fn screen(panel: &mut VpnPanel, width: u16, height: u16) -> String {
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

fn panel() -> VpnPanel {
    let wireguard = Vpn {
        kind: Kind::WireGuard,
        ..vpn("home", VpnState::Inactive)
    };
    let other = Vpn {
        kind: Kind::Other("strongswan".into()),
        ..vpn("office", VpnState::Connecting)
    };
    ready(vec![vpn("work", VpnState::Connected), other, wireguard])
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    for status in [Load::Idle, Load::Loading] {
        let mut panel = VpnPanel::new();
        panel.status = status;
        assert!(screen(&mut panel, 60, 5).contains("Looking for VPNs"));
    }
}

#[test]
fn each_way_it_can_fail_is_said_in_its_own_words_and_an_empty_list_says_how_to_add() {
    let mut panel = VpnPanel::new();
    panel.status = Load::Failed(Failure::Unavailable);
    assert!(screen(&mut panel, 80, 5).contains("NetworkManager is not running"));
    panel.status = Load::Failed(Failure::Other("bus is down".into()));
    assert!(screen(&mut panel, 80, 5).contains("bus is down"));
    panel.status = Load::Ready(Snapshot::default());
    assert!(screen(&mut panel, 120, 5).contains("No VPNs saved"));
}

#[test]
fn the_columns_are_titled_in_order_above_the_vpns() {
    let mut panel = panel();
    let buffer = render(&mut panel, 100, 8);
    let (name, title_row) = find(&buffer, "VPN ");
    let mut at = name;
    for title in ["Kind", "State"] {
        let (x, y) = find(&buffer, title);
        assert_eq!(y, title_row, "{title} is on the same line");
        assert!(x > at, "{title} comes after the one before");
        at = x;
    }
    assert_eq!(buffer[(name, title_row)].fg, palette::muted());
    assert!(find(&buffer, "work").1 > title_row);
}

#[test]
fn each_row_shows_its_kind_and_its_state_in_its_own_color() {
    let mut panel = panel();
    let buffer = render(&mut panel, 100, 8);
    let text = rows(&buffer).join("\n");
    for part in ["OpenVPN", "WireGuard", "strongswan"] {
        assert!(text.contains(part), "{part}");
    }
    for (word, color) in [
        ("Connected", palette::good()),
        ("Connecting", palette::warn()),
        ("Not connected", palette::muted()),
    ] {
        let (x, y) = find(&buffer, word);
        assert_eq!(buffer[(x, y)].fg, color, "{word}");
    }
}

#[test]
fn the_row_under_the_cursor_is_highlighted_and_marked() {
    let mut panel = panel();
    let buffer = render(&mut panel, 100, 8);
    let (x, y) = find(&buffer, "work");
    assert_eq!(buffer[(x, y)].bg, palette::surface());
    let (ox, oy) = find(&buffer, "office");
    assert_ne!(buffer[(ox, oy)].bg, palette::surface());
    assert!(rows(&buffer)[usize::from(y)].contains('\u{25b8}'));
}

#[test]
fn a_plugin_that_names_nothing_is_called_other() {
    assert_eq!(kind(&Kind::Other(String::new())), "Other");
}

#[test]
fn deleting_asks_in_yellow_below_the_list_before_any_notice() {
    let mut panel = panel();
    panel.deleting = Pinned::of(&vpn("work", VpnState::Inactive));
    panel.notice = Some("ignored while asking".into());
    let buffer = render(&mut panel, 100, 8);
    let (x, y) = find(&buffer, "Delete work");
    assert_eq!((y, buffer[(x, y)].fg), (7, palette::warn()));
    assert!(!rows(&buffer).join("\n").contains("ignored"));
}

#[test]
fn a_failed_command_is_shown_below_and_pending_work_too() {
    let mut panel = panel();
    panel.pending = 1;
    assert!(screen(&mut panel, 100, 8).contains("Working"));
    panel.notice = Some("Not allowed".into());
    let text = screen(&mut panel, 100, 8);
    assert!(text.contains("Not allowed") && !text.contains("Working"));
}

#[test]
fn the_cursor_stays_in_view_in_a_short_area() {
    let many = (0..20)
        .map(|i| vpn(&format!("vpn{i:02}"), VpnState::Inactive))
        .collect();
    let mut panel = ready(many);
    for _ in 0..15 {
        PanelView::handle_key(&mut panel, KeyCode::Char('j'), Focus::Work);
    }
    assert!(screen(&mut panel, 100, 6).contains("vpn15"));
}

#[test]
fn a_long_name_is_cut_with_an_ellipsis_and_a_short_one_padded() {
    assert_eq!(fit("ab", 4), "ab  ");
    assert_eq!(fit("abcdef", 4), "ab\u{2026} ");
    assert_eq!(fit("abcd", 4), "ab\u{2026} ");
    assert_eq!(fit("abc", 4), "abc ");
}

#[test]
fn a_vpn_that_is_up_shows_its_address_after_the_state_and_more_are_counted() {
    let up = Vpn {
        addresses: vec!["10.8.0.2/24".into()],
        ..vpn("work", VpnState::Connected)
    };
    let two = Vpn {
        addresses: vec!["10.9.0.2/24".into(), "fd00::2/64".into()],
        ..vpn("lab", VpnState::Connected)
    };
    let mut panel = ready(vec![up, two]);
    let buffer = render(&mut panel, 120, 6);
    let (title, title_row) = find(&buffer, "IP in the VPN");
    let (address, row) = find(&buffer, "10.8.0.2/24");
    assert!(row > title_row);
    assert_eq!(address, title, "the address is under its title");
    assert!(find(&buffer, "10.9.0.2/24 +1").1 > title_row);
    assert!(address > find(&buffer, "Connected").0);
}
