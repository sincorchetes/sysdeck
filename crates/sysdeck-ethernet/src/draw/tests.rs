use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    model::{Snapshot, tests::link},
    panel::tests::ready,
};

fn render(panel: &mut EthernetPanel, width: u16, height: u16) -> Buffer {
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

fn screen(panel: &mut EthernetPanel, width: u16, height: u16) -> String {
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

fn configured() -> Link {
    Link {
        addresses: vec!["192.168.1.5/24".into(), "10.0.0.2/8".into()],
        gateway: Some("192.168.1.1".into()),
        dns: vec!["1.1.1.1".into(), "9.9.9.9".into()],
        addresses6: vec!["fd00:1::5/64".into()],
        gateway6: Some("fe80::ffff".into()),
        dns6: vec!["fd00::53".into()],
        profile: Some("/p/1".into()),
        ..link("eth0", LinkState::Connected)
    }
}

fn panel() -> EthernetPanel {
    let mut unplugged = link("eth1", LinkState::Unavailable);
    unplugged.carrier = false;
    unplugged.speed_mbps = None;
    ready(vec![configured(), unplugged])
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    for status in [Load::Idle, Load::Loading] {
        let mut panel = EthernetPanel::new();
        panel.status = status;
        assert!(screen(&mut panel, 60, 5).contains("Looking for network interfaces"));
    }
}

#[test]
fn each_way_it_can_fail_is_said_in_its_own_words() {
    let mut panel = EthernetPanel::new();
    panel.status = Load::Failed(Failure::Unavailable);
    assert!(screen(&mut panel, 80, 5).contains("NetworkManager is not running"));
    panel.status = Load::Failed(Failure::Other("bus is down".into()));
    assert!(screen(&mut panel, 80, 5).contains("bus is down"));
    panel.status = Load::Ready(Snapshot::default());
    assert!(screen(&mut panel, 80, 5).contains("No wired network interface"));
}

#[test]
fn the_columns_are_titled_in_order_above_the_interfaces() {
    let mut panel = panel();
    let buffer = render(&mut panel, 100, 14);
    let (name, title_row) = find(&buffer, "Interface");
    let mut at = name;
    for title in ["State", "Cable", "Speed", "Address"] {
        let (x, y) = find(&buffer, title);
        assert_eq!(y, title_row, "{title} is on the same line");
        assert!(x > at, "{title} comes after the one before");
        at = x;
    }
    assert_eq!(buffer[(name, title_row)].fg, palette::muted());
}

#[test]
fn each_row_shows_state_cable_speed_and_first_address() {
    let mut panel = panel();
    let text = screen(&mut panel, 100, 14);
    let first = text.lines().find(|l| l.contains("eth0  ")).unwrap();
    for part in ["Connected", "Plugged", "1000 Mb/s", "192.168.1.5/24"] {
        assert!(first.contains(part), "{part}");
    }
    assert!(
        !first.contains("10.0.0.2"),
        "only the first address in the row"
    );
    let second = text.lines().find(|l| l.contains("eth1  ")).unwrap();
    for part in ["Unavailable", "Unplugged"] {
        assert!(second.contains(part), "{part}");
    }
    assert!(second.contains("-"));
}

#[test]
fn the_state_is_colored_and_the_cursor_row_is_highlighted() {
    let mut panel = panel();
    let buffer = render(&mut panel, 100, 14);
    let (x, y) = find(&buffer, "Connected");
    assert_eq!(buffer[(x, y)].fg, palette::good());
    assert_eq!(buffer[(x, y)].bg, palette::surface());
    let (ux, uy) = find(&buffer, "Unavailable");
    assert_eq!(buffer[(ux, uy)].fg, palette::muted());
    assert_ne!(buffer[(ux, uy)].bg, palette::surface());
    for (state, color) in [
        (LinkState::Disconnected, palette::text()),
        (LinkState::Connecting, palette::warn()),
    ] {
        assert_eq!(super::state(state).1, color);
    }
}

#[test]
fn the_detail_of_the_interface_under_the_cursor_is_below_the_list() {
    let mut panel = panel();
    let buffer = render(&mut panel, 100, 14);
    let text = rows(&buffer).join("\n");
    for part in [
        "AA:BB:CC:DD:EE:FF",
        "192.168.1.5/24, 10.0.0.2/8, fd00:1::5/64",
        "192.168.1.1, fe80::ffff",
        "1.1.1.1, 9.9.9.9, fd00::53",
        "Saved",
    ] {
        assert!(text.contains(part), "{part}");
    }
    assert!(find(&buffer, "Gateway").1 > find(&buffer, "eth1").1);
}

#[test]
fn what_is_missing_in_the_detail_is_a_dash_and_a_missing_profile_is_said() {
    let mut panel = ready(vec![link("eth0", LinkState::Disconnected)]);
    let text = screen(&mut panel, 100, 14);
    let row = |label: &str| text.lines().find(|l| l.contains(label)).unwrap().to_owned();
    assert!(row("Addresses").trim_end().ends_with('-'));
    assert!(row("Gateway").trim_end().ends_with('-'));
    assert!(row("DNS").trim_end().ends_with('-'));
    assert!(row("Profile").contains("None"));
}

#[test]
fn a_failed_command_is_shown_below_and_pending_work_too() {
    let mut panel = panel();
    panel.pending = 1;
    assert!(screen(&mut panel, 100, 14).contains("Working"));
    panel.notice = Some("Not allowed".into());
    let text = screen(&mut panel, 100, 14);
    assert!(text.contains("Not allowed") && !text.contains("Working"));
}

#[test]
fn the_cursor_stays_in_view_in_a_short_area() {
    let links = (0..20)
        .map(|i| link(&format!("veth{i:02}"), LinkState::Disconnected))
        .collect();
    let mut panel = ready(links);
    for _ in 0..15 {
        PanelView::handle_key(&mut panel, KeyCode::Char('j'), Focus::Work);
    }
    assert!(screen(&mut panel, 100, 12).contains("veth15"));
}

#[test]
fn a_long_name_is_cut_with_an_ellipsis_and_a_short_one_padded() {
    assert_eq!(fit("ab", 4), "ab  ");
    assert_eq!(fit("abcdef", 4), "ab\u{2026} ");
    assert_eq!(fit("abcd", 4), "ab\u{2026} ");
    assert_eq!(fit("abc", 4), "abc ");
}

fn bond_link() -> Link {
    Link {
        kind: LinkKind::Bond,
        members: vec!["eth1".into(), "eth2".into()],
        bond_mode: Some("802.3ad".into()),
        ..link("bond0", LinkState::Connected)
    }
}

#[test]
fn a_bond_shows_its_mode_and_its_interfaces_in_the_detail() {
    let mut panel = ready(vec![bond_link()]);
    let text = screen(&mut panel, 100, 16);
    let row = text.lines().find(|l| l.contains("Bond")).unwrap();
    assert!(
        row.contains("mode 802.3ad, interfaces: eth1, eth2"),
        "{row}"
    );
}

#[test]
fn a_member_shows_which_bond_it_is_part_of_and_the_rest_a_dash() {
    let member = Link {
        master: Some("bond0".into()),
        ..link("eth1", LinkState::Connected)
    };
    let mut panel = ready(vec![member]);
    assert!(screen(&mut panel, 100, 16).contains("member of bond0"));
    let mut plain = ready(vec![link("eth0", LinkState::Connected)]);
    let text = screen(&mut plain, 100, 16);
    assert!(
        text.lines()
            .find(|l| l.contains("Bond"))
            .unwrap()
            .trim_end()
            .ends_with('-')
    );
}

#[test]
fn deleting_a_bond_asks_in_yellow_below_the_list_before_any_notice() {
    let mut panel = ready(vec![bond_link()]);
    panel.deleting = Some("bond0".into());
    panel.notice = Some("ignored while asking".into());
    let buffer = render(&mut panel, 100, 16);
    let (x, y) = find(&buffer, "Delete bond0");
    assert_eq!(buffer[(x, y)].fg, palette::warn());
    assert!(!rows(&buffer).join("\n").contains("ignored"));
}
