use super::*;
use crate::{model::Kind, model::tests::vpn};

pub(crate) fn snapshot(vpns: Vec<Vpn>) -> Snapshot {
    Snapshot {
        vpns,
        keyring_open: false,
    }
}

/// A panel that has been shown and has read this state.
pub(crate) fn ready(vpns: Vec<Vpn>) -> VpnPanel {
    let mut panel = VpnPanel::new();
    panel.on_open();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot(vpns)))));
    panel
}

/// A panel that has not been shown yet, so its commands can be read back.
pub(crate) fn unopened(vpns: Vec<Vpn>) -> VpnPanel {
    let mut panel = VpnPanel::new();
    panel.status = Load::Ready(snapshot(vpns));
    panel
}

fn two() -> Vec<Vpn> {
    vec![
        vpn("work", VpnState::Connected),
        vpn("home", VpnState::Inactive),
    ]
}

pub(crate) fn press(panel: &mut VpnPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

/// The commands the panel has sent, in order. The panel keeps its end of the channel
/// until the job takes it; the tests take it here instead of running the job.
pub(crate) fn sent(panel: &mut VpnPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[test]
fn nothing_is_asked_until_the_panel_is_shown() {
    let mut panel = VpnPanel::new();
    assert_eq!(panel.status, Load::Idle);
    assert_eq!(panel.on_open().len(), 1);
    assert_eq!(panel.status, Load::Loading);
    assert!(panel.on_open().is_empty(), "only the first time");
}

#[test]
fn the_state_the_job_reports_is_kept_and_so_is_a_failure() {
    let mut panel = VpnPanel::new();
    panel.apply(Box::new(Message::Snapshot(Err(Failure::Unavailable))));
    assert_eq!(panel.status, Load::Failed(Failure::Unavailable));
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot::default()))));
    assert_eq!(panel.status, Load::Ready(Snapshot::default()));
    panel.apply(Box::new(7_u32));
    assert_eq!(
        panel.status,
        Load::Ready(Snapshot::default()),
        "other messages are ignored"
    );
}

#[test]
fn the_cursor_moves_stays_on_the_list_and_follows_its_vpn_when_it_reorders() {
    let mut panel = ready(two());
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.cursor(), 1, "not past the last");
    let swapped = vec![
        vpn("home", VpnState::Connected),
        vpn("work", VpnState::Inactive),
    ];
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot(swapped)))));
    assert_eq!(
        panel.current().unwrap().name,
        "home",
        "it is still on the one it chose"
    );
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn keys_do_nothing_while_the_sidebar_has_the_focus() {
    let mut panel = ready(two());
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!((panel.cursor(), panel.pending), (0, 0));
}

#[test]
fn enter_connects_a_vpn_that_is_down_and_takes_down_one_that_is_up() {
    for key in [KeyCode::Enter, KeyCode::Char('c')] {
        let mut down = unopened(vec![vpn("home", VpnState::Inactive)]);
        press(&mut down, key);
        let connect = Command::Connect {
            profile: "/p/home".into(),
        };
        assert_eq!(sent(&mut down), [connect]);
        assert_eq!(down.pending, 1);
    }
    for state in [VpnState::Connected, VpnState::Connecting] {
        let mut up = unopened(vec![vpn("work", state)]);
        press(&mut up, KeyCode::Enter);
        let disconnect = Command::Disconnect {
            active: "/a/work".into(),
        };
        assert_eq!(sent(&mut up), [disconnect], "{state:?}");
    }
}

#[test]
fn a_vpn_that_is_going_down_is_left_alone() {
    let mut panel = unopened(vec![vpn("work", VpnState::Disconnecting)]);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn x_asks_before_deleting_and_only_y_confirms() {
    let mut panel = unopened(two());
    press(&mut panel, KeyCode::Char('x'));
    assert_eq!(panel.deleting_name(), Some("work"));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Char('n'));
    assert!(panel.deleting.is_none() && !panel.captures_text());
    assert!(sent(&mut panel).is_empty());

    let mut again = unopened(two());
    press(&mut again, KeyCode::Char('x'));
    press(&mut again, KeyCode::Char('y'));
    assert_eq!(
        sent(&mut again),
        [Command::Delete {
            profile: "/p/work".into(),
            uuid: "uuid-work".into(),
        }]
    );
}

#[test]
fn the_uuid_is_the_one_of_the_question_even_if_the_path_is_given_to_another_vpn() {
    let mut panel = unopened(two());
    press(&mut panel, KeyCode::Char('x'));
    let mut other = two();
    other[0].uuid = Some("uuid-stranger".into());
    panel.status = Load::Ready(snapshot(other));
    assert_eq!(
        panel.deleting_name(),
        None,
        "the name is not the stranger's"
    );
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(
        sent(&mut panel),
        [Command::Delete {
            profile: "/p/work".into(),
            uuid: "uuid-work".into(),
        }]
    );
}

#[test]
fn a_vpn_without_a_uuid_cannot_be_asked_about() {
    let mut vpns = two();
    vpns[0].uuid = None;
    let mut panel = unopened(vpns);
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.deleting.is_none());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_vpn_that_went_away_while_asking_has_no_name_to_ask_about() {
    let mut panel = unopened(two());
    press(&mut panel, KeyCode::Char('x'));
    panel.status = Load::Ready(snapshot(vec![]));
    assert_eq!(panel.deleting_name(), None);
}

#[test]
fn without_vpns_the_keys_ask_nothing() {
    let mut panel = unopened(vec![]);
    for key in [
        KeyCode::Enter,
        KeyCode::Char('e'),
        KeyCode::Char('x'),
        KeyCode::Char('j'),
    ] {
        press(&mut panel, key);
    }
    assert!(panel.deleting.is_none());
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
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert_eq!(
        (panel.pending, panel.notice.as_deref()),
        (0, None),
        "never below zero"
    );
}

#[test]
fn a_full_queue_says_it_is_busy() {
    let mut panel = unopened(vec![vpn("home", VpnState::Inactive)]);
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Enter);
    }
    assert_eq!(panel.pending, QUEUED_COMMANDS);
    assert!(panel.notice.is_some());
}

#[test]
fn the_keys_are_listed_for_the_help() {
    assert_eq!(ready(two()).shortcuts().len(), 1);
}

#[test]
fn the_panel_draws_through_the_trait() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = ready(two());
    let mut terminal = Terminal::new(TestBackend::new(100, 8)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..8)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("work") && text.contains("OpenVPN"));
    assert_eq!(vpn("x", VpnState::Inactive).kind, Kind::OpenVpn);
}
