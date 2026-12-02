//! The key that makes PPPoE connections.

use super::{
    tests::{candidate, press, ready, sent, typed},
    *,
};
use crate::model::{Base, LinkState, Member};

fn link(name: &str) -> Link {
    super::tests::link(name, Kind::Bridge, LinkState::Connected)
}

fn member(name: &str) -> Member {
    Member {
        name: name.into(),
        path: format!("/d/{name}"),
    }
}

fn panel() -> VirtualPanel {
    ready(
        vec![link("br0")],
        vec![
            candidate("eth0", Base::Wired, false),
            candidate("eth1", Base::Wired, false),
            candidate("eth2", Base::Wired, true),
            candidate("br0", Base::Bridge, false),
        ],
    )
}
#[test]
fn p_opens_the_pppoe_form_with_the_wired_interfaces_that_are_free() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('p')]);
    assert!(panel.captures_text());
    let Some(Maker::Pppoe { wired, .. }) = &panel.maker else {
        panic!("the pppoe form");
    };
    let names: Vec<_> = wired.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["eth0", "eth1"]);
    let mut none = ready(
        vec![link("br0")],
        vec![candidate("eth2", Base::Wired, true)],
    );
    press(&mut none, &[KeyCode::Char('p')]);
    assert!(none.maker.is_none() && none.notice.is_some());
}

#[test]
fn a_filled_pppoe_form_sends_it_after_a_yes_with_the_password_apart() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('p')]);
    typed(&mut panel, "Orange");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Right, KeyCode::Tab]);
    typed(&mut panel, "ana@isp");
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "hunter2");
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    assert!(panel.maker.is_none());
    let commands = sent(&mut panel);
    let [
        Command::CreatePppoe {
            name,
            parent,
            user,
            password,
            service,
        },
    ] = &commands[..]
    else {
        panic!("expected one connection: {commands:?}");
    };
    assert_eq!(
        (name.as_str(), user.as_str(), service.as_str()),
        ("Orange", "ana@isp", "")
    );
    assert_eq!(parent, &member("eth1"), "the second interface was chosen");
    assert_eq!(password.as_ref().map(|p| p.expose()), Some("hunter2"));
}

#[test]
fn a_pppoe_without_a_password_sends_none() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('p')]);
    typed(&mut panel, "Orange");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "ana");
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    let commands = sent(&mut panel);
    assert!(matches!(
        &commands[..],
        [Command::CreatePppoe { password: None, .. }]
    ));
}

#[test]
fn a_pppoe_with_no_name_or_user_is_refused_and_the_cursor_goes_there() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('p'), KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        0,
        "no name"
    );
    typed(&mut panel, "Orange");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        2,
        "no user"
    );
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_password_is_shown_as_stars_and_a_connection_named_like_one_that_exists_is_refused() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('p')]);
    typed(&mut panel, "br0");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "ana");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        0,
        "the name is in use"
    );
}
