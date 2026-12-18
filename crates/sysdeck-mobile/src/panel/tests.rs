use sysdeck_core::gsm_profile::GsmProfile;

use super::*;
use crate::model::{LinkState, Technology, arrange};

pub(crate) fn modem(name: &str, state: LinkState, lock: Lock) -> Modem {
    Modem {
        path: format!("/d/{name}"),
        name: name.into(),
        state,
        operator: Some("Orange".into()),
        technology: Technology::Lte,
        signal: Some(70),
        lock,
        sim: Some(format!("/org/freedesktop/ModemManager1/SIM/{name}")),
        addresses: vec![],
    }
}

pub(crate) fn profile(name: &str) -> Profile {
    Profile {
        path: format!("/p/{name}"),
        uuid: Some(format!("uuid-{name}")),
        gsm: GsmProfile {
            name: name.into(),
            apn: "internet".into(),
            username: String::new(),
            password: None,
            pin: None,
            home_only: false,
            number: String::new(),
        },
    }
}

/// A panel that has been shown and has read this state.
pub(crate) fn ready(modems: Vec<Modem>, profiles: Vec<Profile>) -> MobilePanel {
    let mut panel = MobilePanel::new();
    panel.status = Load::Ready(arrange(modems, profiles));
    panel
}

pub(crate) fn press(panel: &mut MobilePanel, keys: &[KeyCode]) {
    for key in keys {
        assert!(panel.handle_key(*key, Focus::Work).is_empty());
    }
}

pub(crate) fn typed(panel: &mut MobilePanel, text: &str) {
    for c in text.chars() {
        press(panel, &[KeyCode::Char(c)]);
    }
}

pub(crate) fn sent(panel: &mut MobilePanel) -> Vec<Command> {
    let receiver = panel.waiting.as_mut().expect("the job has taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn usual() -> MobilePanel {
    ready(
        vec![modem("m0", LinkState::Disconnected, Lock::None)],
        vec![profile("alpha"), profile("beta")],
    )
}

#[test]
fn before_the_job_starts_there_is_nothing_and_opening_starts_it_once() {
    let mut panel = MobilePanel::new();
    assert!(panel.current().is_none());
    assert_eq!(panel.on_open().len(), 1);
    assert!(matches!(panel.status, Load::Loading));
    assert!(panel.on_open().is_empty(), "the job is started only once");
}

#[test]
fn the_cursor_goes_over_the_modems_then_the_profiles_and_stays_on_its_line_when_the_list_reorders()
{
    let mut panel = usual();
    assert_eq!(panel.current(), Some(Row::Modem(0)));
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char('j')]);
    assert_eq!(panel.current(), Some(Row::Profile(1)));
    press(&mut panel, &[KeyCode::Char('j')]);
    assert_eq!(panel.cursor(), 2, "it stops at the last");
    let reordered = arrange(
        vec![
            modem("m0", LinkState::Disconnected, Lock::None),
            modem("m1", LinkState::Connected, Lock::None),
        ],
        vec![profile("alpha"), profile("beta")],
    );
    panel.apply(Box::new(Message::Snapshot(Ok(reordered))));
    assert_eq!(panel.current(), Some(Row::Profile(1)), "still on beta");
    press(
        &mut panel,
        &[KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Up],
    );
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn keys_are_ignored_unless_the_work_area_has_the_focus() {
    let mut panel = usual();
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn enter_on_a_modem_connects_it_with_the_first_profile() {
    let mut panel = usual();
    press(&mut panel, &[KeyCode::Enter]);
    let connect = Command::Connect {
        device: "/d/m0".into(),
        profile: "/p/alpha".into(),
    };
    assert_eq!(sent(&mut panel), [connect]);
}

#[test]
fn enter_on_a_profile_connects_it_on_the_first_modem_that_is_not_connected() {
    let mut panel = ready(
        vec![
            modem("m0", LinkState::Connected, Lock::None),
            modem("m1", LinkState::Disconnected, Lock::None),
        ],
        vec![profile("alpha"), profile("beta")],
    );
    press(
        &mut panel,
        &[
            KeyCode::Char('j'),
            KeyCode::Char('j'),
            KeyCode::Char('j'),
            KeyCode::Enter,
        ],
    );
    let connect = Command::Connect {
        device: "/d/m1".into(),
        profile: "/p/beta".into(),
    };
    assert_eq!(sent(&mut panel), [connect]);
}

#[test]
fn with_no_profile_no_modem_or_a_locked_sim_it_says_so_and_connects_nothing() {
    let mut none = ready(
        vec![modem("m0", LinkState::Disconnected, Lock::None)],
        vec![],
    );
    press(&mut none, &[KeyCode::Enter]);
    assert!(none.notice.is_some() && sent(&mut none).is_empty());
    let mut no_modem = ready(vec![], vec![profile("alpha")]);
    press(&mut no_modem, &[KeyCode::Enter]);
    assert!(no_modem.notice.is_some() && sent(&mut no_modem).is_empty());
    let mut locked = ready(
        vec![modem("m0", LinkState::Disconnected, Lock::Pin)],
        vec![profile("alpha")],
    );
    press(&mut locked, &[KeyCode::Enter]);
    assert!(locked.notice.is_some() && sent(&mut locked).is_empty());
}

#[test]
fn d_takes_a_modem_down_and_does_nothing_on_a_profile() {
    let mut panel = usual();
    press(&mut panel, &[KeyCode::Char('d')]);
    assert_eq!(
        sent(&mut panel),
        [Command::Disconnect {
            device: "/d/m0".into()
        }]
    );
    let mut on_profile = usual();
    press(&mut on_profile, &[KeyCode::Char('j'), KeyCode::Char('d')]);
    assert!(sent(&mut on_profile).is_empty());
}

#[test]
fn x_asks_first_and_only_a_yes_deletes_a_profile() {
    let mut panel = usual();
    press(&mut panel, &[KeyCode::Char('x')]);
    assert!(!panel.captures_text(), "not on a modem");
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char('x')]);
    assert!(panel.captures_text());
    press(&mut panel, &[KeyCode::Char('n')]);
    assert!(sent(&mut panel).is_empty() && !panel.captures_text());
    press(&mut panel, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert_eq!(
        sent(&mut panel),
        [Command::Delete {
            path: "/p/alpha".into(),
            uuid: "uuid-alpha".into(),
        }]
    );
}

#[test]
fn a_profile_without_a_uuid_cannot_be_asked_about() {
    let mut nameless = profile("alpha");
    nameless.uuid = None;
    let modems = vec![modem("m0", LinkState::Disconnected, Lock::None)];
    let mut panel = ready(modems, vec![nameless]);
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char('x')]);
    assert!(panel.deleting.is_none());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_command_that_finishes_clears_the_wait_and_a_failure_is_told() {
    let mut panel = usual();
    panel.pending = 2;
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert_eq!(panel.pending, 1);
    panel.apply(Box::new(Message::Done(Err("denied".into()))));
    assert_eq!(
        (panel.pending, panel.notice.as_deref()),
        (0, Some("denied"))
    );
    press(&mut panel, &[KeyCode::Char('j')]);
    assert_eq!(panel.notice, None, "the next key clears it");
}

#[test]
fn a_full_queue_says_so_and_messages_that_are_not_ours_are_ignored() {
    let mut panel = usual();
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, &[KeyCode::Enter]);
    }
    assert!(panel.notice.is_some());
    panel.apply(Box::new("not a message"));
    assert!(matches!(panel.status, Load::Ready(_)));
}

#[test]
fn the_help_lists_every_key() {
    let groups = usual().shortcuts();
    let keys: Vec<&str> = groups
        .iter()
        .flat_map(|g| g.shortcuts.iter())
        .map(|s| s.keys.as_str())
        .collect();
    for wanted in ["j/k", "Enter/c", "d", "u", "n", "e", "x"] {
        assert!(keys.contains(&wanted), "{wanted}");
    }
}
