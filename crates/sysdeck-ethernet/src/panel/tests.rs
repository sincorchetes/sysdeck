use super::*;
use crate::model::tests::link;

pub(crate) fn snapshot(links: Vec<Link>) -> Snapshot {
    Snapshot { links }
}

/// A panel that has been shown and has read this state.
pub(crate) fn ready(links: Vec<Link>) -> EthernetPanel {
    let mut panel = EthernetPanel::new();
    panel.on_open();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot(links)))));
    panel
}

/// A panel that has not been shown yet, so its commands can be read back.
pub(crate) fn unopened(links: Vec<Link>) -> EthernetPanel {
    let mut panel = EthernetPanel::new();
    panel.status = Load::Ready(snapshot(links));
    panel
}

fn two() -> Vec<Link> {
    vec![
        link("eth0", LinkState::Connected),
        link("eth1", LinkState::Disconnected),
    ]
}

fn press(panel: &mut EthernetPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

/// The commands the panel has sent, in order. The panel keeps its end of the channel
/// until the job takes it; the tests take it here instead of running the job.
fn sent(panel: &mut EthernetPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[test]
fn nothing_is_asked_until_the_panel_is_shown() {
    let mut panel = EthernetPanel::new();
    assert_eq!(panel.status, Load::Idle);
    assert_eq!(panel.on_open().len(), 1);
    assert_eq!(panel.status, Load::Loading);
    assert!(panel.on_open().is_empty(), "only the first time");
}

#[test]
fn the_state_the_job_reports_is_kept_and_so_is_a_failure() {
    let mut panel = EthernetPanel::new();
    panel.apply(Box::new(Message::Snapshot(Err(Failure::Unavailable))));
    assert_eq!(panel.status, Load::Failed(Failure::Unavailable));
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot::default()))));
    assert_eq!(panel.status, Load::Ready(Snapshot::default()));
}

#[test]
fn messages_of_other_types_are_ignored() {
    let mut panel = EthernetPanel::new();
    panel.apply(Box::new(7_u32));
    assert_eq!(panel.status, Load::Idle);
}

#[test]
fn the_cursor_moves_and_stays_on_the_list() {
    let mut panel = ready(two());
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.cursor(), 1, "not past the last");
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor(), 0, "not before the first");
}

#[test]
fn the_cursor_follows_its_interface_when_the_list_reorders() {
    let mut panel = ready(two());
    press(&mut panel, KeyCode::Char('j'));
    let swapped = vec![
        link("eth1", LinkState::Connected),
        link("eth0", LinkState::Disconnected),
    ];
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot(swapped)))));
    assert_eq!(panel.cursor(), 0);
    assert_eq!(panel.current().unwrap().name, "eth1");
}

#[test]
fn keys_do_nothing_while_the_sidebar_has_the_focus() {
    let mut panel = ready(two());
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn an_interface_that_is_down_with_a_cable_is_connected_with_its_profile() {
    let mut down = link("eth1", LinkState::Disconnected);
    down.profile = Some("/p/1".into());
    for key in [KeyCode::Enter, KeyCode::Char('c')] {
        let mut panel = unopened(vec![down.clone()]);
        press(&mut panel, key);
        let command = Command::Connect {
            interface: "/nm/eth1".into(),
            name: "eth1".into(),
            profile: Some("/p/1".into()),
        };
        assert_eq!(sent(&mut panel), [command]);
        assert_eq!(panel.pending, 1);
    }
}

#[test]
fn without_a_profile_the_connection_asks_for_a_new_one() {
    let mut panel = unopened(vec![link("eth1", LinkState::Disconnected)]);
    press(&mut panel, KeyCode::Enter);
    let commands = sent(&mut panel);
    let [Command::Connect { profile, .. }] = commands.as_slice() else {
        panic!("expected one connection");
    };
    assert_eq!(*profile, None);
}

#[test]
fn an_interface_without_a_cable_says_so_instead_of_connecting() {
    for state in [LinkState::Disconnected, LinkState::Unavailable] {
        let mut unplugged = link("eth1", state);
        unplugged.carrier = false;
        let mut panel = unopened(vec![unplugged]);
        press(&mut panel, KeyCode::Enter);
        assert!(sent(&mut panel).is_empty());
        assert!(panel.notice.as_deref().unwrap().contains("no cable"));
    }
}

#[test]
fn an_interface_already_up_or_unusable_is_not_connected_again() {
    for state in [
        LinkState::Connected,
        LinkState::Connecting,
        LinkState::Unavailable,
    ] {
        let mut panel = unopened(vec![link("eth1", state)]);
        press(&mut panel, KeyCode::Enter);
        assert!(sent(&mut panel).is_empty(), "{state:?}");
        assert_eq!(panel.notice, None);
    }
}

#[test]
fn d_takes_down_only_an_interface_that_is_up() {
    for (state, expected) in [
        (LinkState::Connected, 1),
        (LinkState::Connecting, 1),
        (LinkState::Disconnected, 0),
        (LinkState::Unavailable, 0),
    ] {
        let mut panel = unopened(vec![link("eth0", state)]);
        press(&mut panel, KeyCode::Char('d'));
        assert_eq!(sent(&mut panel).len(), expected, "{state:?}");
    }
}

#[test]
fn without_interfaces_the_keys_ask_nothing() {
    let mut panel = unopened(vec![]);
    for key in [KeyCode::Enter, KeyCode::Char('d'), KeyCode::Char('j')] {
        press(&mut panel, key);
    }
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_command_that_fails_leaves_a_notice_that_the_next_key_clears() {
    let mut panel = ready(two());
    panel.pending = 1;
    panel.apply(Box::new(Message::Done(Err("no".into()))));
    assert_eq!((panel.pending, panel.notice.as_deref()), (0, Some("no")));
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.notice, None);
}

#[test]
fn a_command_that_works_leaves_no_notice_and_the_count_never_goes_below_zero() {
    let mut panel = ready(two());
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert_eq!((panel.pending, panel.notice.as_deref()), (0, None));
}

#[test]
fn a_full_queue_says_it_is_busy() {
    let mut panel = unopened(vec![link("eth0", LinkState::Connected)]);
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Char('d'));
    }
    assert_eq!(panel.pending, QUEUED_COMMANDS);
    assert!(panel.notice.is_some());
}

#[test]
fn the_keys_are_listed_for_the_help() {
    let groups = ready(two()).shortcuts();
    assert_eq!(groups.len(), 1);
}
