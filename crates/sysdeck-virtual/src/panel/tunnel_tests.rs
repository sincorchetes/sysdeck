//! The key that makes tunnels.

use super::{
    tests::{candidate, press, ready, sent, typed},
    *,
};
use crate::{
    model::{Base, LinkState, Member, Tunnel},
    nm::TunnelSpec,
};

fn panel() -> VirtualPanel {
    ready(
        vec![super::tests::link(
            "br0",
            Kind::Bridge,
            LinkState::Connected,
        )],
        vec![
            candidate("eth0", Base::Wired, false),
            candidate("eth1", Base::Wired, true),
        ],
    )
}

fn member(name: &str) -> Member {
    Member {
        name: name.into(),
        path: format!("/d/{name}"),
    }
}

#[test]
fn t_opens_the_tunnel_form_even_with_nothing_free_and_it_takes_every_key() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('t')]);
    assert!(panel.captures_text());
    let Some(Maker::Tunnel { parents, .. }) = &panel.maker else {
        panic!("the tunnel form");
    };
    assert_eq!(parents, &[member("eth0")], "not the one that is taken");
    let mut bare = ready(vec![], vec![]);
    press(&mut bare, &[KeyCode::Char('t')]);
    assert!(
        bare.maker.is_some(),
        "a tunnel needs no interface of its own"
    );
}

#[test]
fn a_filled_gre_form_sends_it_after_a_yes() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('t'), KeyCode::Tab]);
    typed(&mut panel, "tun0");
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "10.0.0.1");
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "10.0.0.2");
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    assert!(panel.maker.is_none());
    let make = Command::CreateTunnel(TunnelSpec {
        tunnel: Tunnel::Gre,
        name: "tun0".into(),
        parent: None,
        local: "10.0.0.1".into(),
        remote: "10.0.0.2".into(),
        id: 0,
    });
    assert_eq!(sent(&mut panel), [make]);
}

#[test]
fn the_kind_and_the_interface_it_goes_over_are_chosen_with_the_arrows() {
    let mut panel = panel();
    press(
        &mut panel,
        &[KeyCode::Char('t'), KeyCode::Right, KeyCode::Right],
    );
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "vx1");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "42");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Right]);
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    let make = Command::CreateTunnel(TunnelSpec {
        tunnel: Tunnel::Vxlan,
        name: "vx1".into(),
        parent: Some(member("eth0")),
        local: String::new(),
        remote: String::new(),
        id: 42,
    });
    assert_eq!(sent(&mut panel), [make]);
}

#[test]
fn what_is_wrong_is_refused_in_the_form_and_the_cursor_goes_to_the_row() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('t'), KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        1,
        "no name"
    );
    typed(&mut panel, "tun0");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        3,
        "no other end"
    );
    typed(&mut panel, "10.0.0.");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        3,
        "not an address"
    );
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_addresses_take_only_digits_and_dots_and_a_vxlan_without_an_id_is_refused() {
    let mut panel = panel();
    press(
        &mut panel,
        &[
            KeyCode::Char('t'),
            KeyCode::Right,
            KeyCode::Right,
            KeyCode::Tab,
        ],
    );
    typed(&mut panel, "vx1");
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "1.2a.3:4");
    assert_eq!(panel.maker.as_ref().unwrap().form().typed(2), "1.2.34");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        2,
        "that is not an address"
    );
    for _ in 0..6 {
        press(&mut panel, &[KeyCode::Backspace]);
    }
    typed(&mut panel, "10.0.0.1");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        4,
        "no VXLAN id"
    );
}
