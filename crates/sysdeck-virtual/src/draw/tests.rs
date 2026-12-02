use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};

use super::*;
use crate::{
    model::{Link, LinkState},
    panel::tests::{link, press, ready},
};

fn render(panel: &mut VirtualPanel, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    terminal.backend().buffer().clone()
}

fn screen(panel: &mut VirtualPanel, width: u16, height: u16) -> String {
    let buffer = render(panel, width, height);
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn panel() -> VirtualPanel {
    let mut bridge = link("br0", Kind::Bridge, LinkState::Connected);
    bridge.members = vec!["eth1".into(), "eth2".into()];
    bridge.addresses = vec!["192.168.5.2/24".into()];
    bridge.mac = "AA:BB:CC:DD:EE:99".into();
    let mut vlan: Link = link("eth0.10", Kind::Vlan, LinkState::Disconnected);
    vlan.parent = Some("eth0".into());
    vlan.vlan_id = Some(10);
    ready(vec![bridge, vlan], vec![])
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    for status in [Load::Idle, Load::Loading] {
        let mut panel = VirtualPanel::new();
        panel.status = status;
        assert!(screen(&mut panel, 60, 5).contains("Looking for virtual interfaces"));
    }
}

#[test]
fn each_way_it_can_fail_is_said_and_an_empty_list_says_how_to_make_one() {
    let mut panel = VirtualPanel::new();
    panel.status = Load::Failed(Failure::Unavailable);
    assert!(screen(&mut panel, 100, 5).contains("NetworkManager is not running"));
    panel.status = Load::Failed(Failure::Other("bus is down".into()));
    assert!(screen(&mut panel, 100, 5).contains("bus is down"));
    let mut empty = ready(vec![], vec![]);
    assert!(screen(&mut empty, 100, 5).contains("Press n to make a bridge"));
}

#[test]
fn the_table_shows_each_interface_with_its_kind_state_and_what_it_is_made_of() {
    let text = screen(&mut panel(), 120, 16);
    for part in [
        "Interface",
        "Kind",
        "State",
        "Made of",
        "Address",
        "br0",
        "Bridge",
        "Connected",
        "eth1, eth2",
        "192.168.5.2/24",
        "eth0.10",
        "VLAN",
        "Not connected",
        "eth0 \u{b7} id 10",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
}

#[test]
fn the_detail_is_of_the_interface_under_the_cursor() {
    let mut panel = panel();
    let text = screen(&mut panel, 120, 16);
    assert!(text.contains("AA:BB:CC:DD:EE:99") && text.contains("saved"));
    press(&mut panel, &[KeyCode::Char('j')]);
    let text = screen(&mut panel, 120, 16);
    assert!(!text.contains("AA:BB:CC:DD:EE:99"));
}

#[test]
fn an_unknown_made_of_is_a_dash() {
    let mut vlan = link("v", Kind::Vlan, LinkState::Connected);
    vlan.profile = None;
    let mut panel = ready(vec![vlan], vec![]);
    let text = screen(&mut panel, 120, 16);
    assert!(text.contains("none (NetworkManager does not manage it)"));
}

#[test]
fn the_line_below_asks_or_says_what_failed_or_that_it_is_working() {
    let mut panel = panel();
    panel.pending = 1;
    assert!(screen(&mut panel, 120, 16).contains("Working..."));
    panel.notice = Some("denied".into());
    assert!(screen(&mut panel, 120, 16).contains("denied"));
    panel.notice = None;
    panel.pending = 0;
    press(&mut panel, &[KeyCode::Char('x')]);
    assert!(screen(&mut panel, 120, 16).contains("Delete br0 and its profile?"));
}

#[test]
fn names_are_cut_to_their_column() {
    let long = link("a-very-long-name", Kind::Bridge, LinkState::Connected);
    let mut panel = ready(vec![long], vec![]);
    assert!(screen(&mut panel, 120, 12).contains('\u{2026}'));
}

#[test]
fn a_pppoe_connection_shows_what_it_goes_over_and_who_it_logs_in_as() {
    let mut pppoe = link("Movistar", Kind::Pppoe, LinkState::Connected);
    pppoe.parent = Some("eth0".into());
    pppoe.user = "ana@isp".into();
    let mut panel = ready(vec![pppoe], vec![]);
    let text = screen(&mut panel, 120, 12);
    assert!(
        text.contains("PPPoE") && text.contains("eth0 \u{b7} ana@isp"),
        "{text}"
    );
}

#[test]
fn tunnels_show_their_two_ends_and_a_vxlan_its_id_and_group() {
    let mut gre = link("tun0", Kind::Gre, LinkState::Connected);
    gre.local = "10.0.0.1".into();
    gre.remote = "10.0.0.2".into();
    let mut open = link("tun1", Kind::Ipip, LinkState::Connected);
    open.remote = "10.0.0.3".into();
    let mut vxlan = link("vx0", Kind::Vxlan, LinkState::Connected);
    vxlan.vlan_id = Some(10);
    vxlan.remote = "239.1.1.1".into();
    let mut alone = link("vx1", Kind::Vxlan, LinkState::Connected);
    alone.vlan_id = Some(11);
    let unknown = link("tun2", Kind::Gre, LinkState::Connected);
    let mut panel = ready(vec![gre, open, vxlan, alone, unknown], vec![]);
    let text = screen(&mut panel, 120, 14);
    for part in [
        "GRE",
        "IPIP",
        "VXLAN",
        "10.0.0.1 \u{2192} 10.0.0.2",
        "* \u{2192} 10.0.0.3",
        "id 10 \u{b7} 239.1.1.1",
        "id 11",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
}
