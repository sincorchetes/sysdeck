//! The key that edits the IP settings of an interface.

use sysdeck_core::netconf::IpConfig;

use super::{
    tests::{link, press, ready, sent},
    *,
};
use crate::model::LinkState;

fn bridge(state: LinkState) -> VirtualPanel {
    ready(vec![link("br0", Kind::Bridge, state)], vec![])
}

fn loaded(panel: &mut VirtualPanel) {
    panel.apply(Box::new(Message::Loaded(Ok(IpConfig::default()))));
}

#[test]
fn e_asks_for_the_settings_and_the_form_opens_when_they_arrive() {
    let mut panel = bridge(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('e')]);
    assert!(panel.editor.is_none(), "not before they arrive");
    assert_eq!(
        sent(&mut panel),
        [Command::Load {
            profile: "/p/br0".into()
        }]
    );
    loaded(&mut panel);
    assert!(panel.editor.is_some() && panel.captures_text());
    assert_eq!(panel.pending, 0);
}

#[test]
fn an_interface_with_no_profile_says_so_and_asks_nothing() {
    let mut bare = link("docker0", Kind::Bridge, LinkState::Connected);
    bare.profile = None;
    let mut panel = ready(vec![bare], vec![]);
    press(&mut panel, &[KeyCode::Char('e')]);
    assert!(panel.notice.is_some() && sent(&mut panel).is_empty());
}

#[test]
fn a_second_e_asks_nothing_more_and_settings_nobody_asked_for_open_nothing() {
    let mut panel = bridge(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('e'), KeyCode::Char('e')]);
    assert_eq!(sent(&mut panel).len(), 1);
    let mut other = bridge(LinkState::Connected);
    loaded(&mut other);
    assert!(other.editor.is_none());
}

#[test]
fn settings_that_cannot_be_read_leave_a_notice_and_no_form() {
    let mut panel = bridge(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('e')]);
    panel.apply(Box::new(Message::Loaded(Err("denied".into()))));
    assert!(panel.editor.is_none());
    assert_eq!(panel.notice.as_deref(), Some("denied"));
}

#[test]
fn the_form_takes_every_key_and_escape_closes_it_without_sending() {
    let mut panel = bridge(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('e')]);
    loaded(&mut panel);
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Esc]);
    assert!(panel.editor.is_none() && !panel.captures_text());
    assert_eq!(sent(&mut panel).len(), 1, "only the request to read");
}

#[test]
fn a_confirmed_form_saves_and_connects_again_only_when_the_interface_is_up() {
    for (state, reapply) in [
        (LinkState::Connected, true),
        (LinkState::Disconnected, false),
    ] {
        let mut panel = bridge(state);
        press(&mut panel, &[KeyCode::Char('e')]);
        loaded(&mut panel);
        press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
        assert!(panel.editor.is_none());
        let commands = sent(&mut panel);
        let Some(Command::Save {
            profile,
            reapply: again,
            ..
        }) = commands.last()
        else {
            panic!("expected a save: {commands:?}");
        };
        assert_eq!((profile.as_str(), *again), ("/p/br0", reapply));
    }
}
