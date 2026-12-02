use super::*;
use crate::model::{Base, Candidate, LinkState, Member};

pub(crate) fn link(name: &str, kind: Kind, state: LinkState) -> Link {
    Link {
        state,
        profile: Some(format!("/p/{name}")),
        path: format!("/d/{name}"),
        ..Link::new("", name, kind)
    }
}

pub(crate) fn candidate(name: &str, base: Base, taken: bool) -> Candidate {
    Candidate {
        member: Member {
            name: name.into(),
            path: format!("/d/{name}"),
        },
        base,
        taken,
    }
}

/// A panel that has been shown and has read this state.
pub(crate) fn ready(links: Vec<Link>, candidates: Vec<Candidate>) -> VirtualPanel {
    let mut panel = VirtualPanel::new();
    panel.status = Load::Ready(Snapshot { links, candidates });
    panel
}

pub(crate) fn press(panel: &mut VirtualPanel, keys: &[KeyCode]) {
    for key in keys {
        assert!(panel.handle_key(*key, Focus::Work).is_empty());
    }
}

pub(crate) fn typed(panel: &mut VirtualPanel, text: &str) {
    for c in text.chars() {
        press(panel, &[KeyCode::Char(c)]);
    }
}

pub(crate) fn sent(panel: &mut VirtualPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn two() -> VirtualPanel {
    ready(
        vec![
            link("br0", Kind::Bridge, LinkState::Connected),
            link("eth0.10", Kind::Vlan, LinkState::Disconnected),
        ],
        vec![],
    )
}

#[test]
fn before_the_job_starts_there_is_nothing_and_opening_starts_it_once() {
    let mut panel = VirtualPanel::new();
    assert!(panel.links().is_empty() && panel.current().is_none());
    assert_eq!(panel.on_open().len(), 1);
    assert!(matches!(panel.status, Load::Loading));
    assert!(panel.on_open().is_empty(), "the job is started only once");
}

#[test]
fn j_and_k_move_the_cursor_and_it_stays_on_the_interface_when_the_list_reorders() {
    let mut panel = two();
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, &[KeyCode::Char('j')]);
    assert_eq!(panel.current().unwrap().name, "eth0.10");
    press(&mut panel, &[KeyCode::Char('j')]);
    assert_eq!(panel.cursor(), 1, "it stops at the last");
    let reordered = vec![
        link("eth0.10", Kind::Vlan, LinkState::Connected),
        link("br0", Kind::Bridge, LinkState::Connected),
    ];
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot {
        links: reordered,
        candidates: vec![],
    }))));
    assert_eq!(panel.current().unwrap().name, "eth0.10");
    press(&mut panel, &[KeyCode::Up, KeyCode::Up]);
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn keys_are_ignored_unless_the_work_area_has_the_focus() {
    let mut panel = two();
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn enter_connects_with_the_saved_profile_and_d_takes_a_device_down() {
    let mut panel = two();
    press(&mut panel, &[KeyCode::Enter]);
    let connect = Command::Connect {
        interface: "/d/br0".into(),
        profile: "/p/br0".into(),
    };
    assert_eq!(sent(&mut panel), [connect]);
    let mut panel = two();
    press(&mut panel, &[KeyCode::Char('d')]);
    assert_eq!(
        sent(&mut panel),
        [Command::Disconnect {
            interface: "/d/br0".into()
        }]
    );
}

#[test]
fn an_interface_with_no_profile_says_so_and_a_saved_one_with_no_device_cannot_be_taken_down() {
    let mut bare = link("docker0", Kind::Bridge, LinkState::Connected);
    bare.profile = None;
    let mut panel = ready(vec![bare], vec![]);
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.notice.is_some() && sent(&mut panel).is_empty());
    let mut saved = link("br9", Kind::Bridge, LinkState::Disconnected);
    saved.path = String::new();
    let mut panel = ready(vec![saved], vec![]);
    press(&mut panel, &[KeyCode::Char('d')]);
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn x_asks_first_and_only_a_yes_deletes() {
    let mut panel = two();
    press(&mut panel, &[KeyCode::Char('x')]);
    assert!(panel.captures_text());
    press(&mut panel, &[KeyCode::Char('n')]);
    assert!(sent(&mut panel).is_empty() && !panel.captures_text());
    let mut panel = two();
    press(&mut panel, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    let delete = Command::Delete {
        name: "br0".into(),
        kind: Kind::Bridge,
    };
    assert_eq!(sent(&mut panel), [delete]);
}

#[test]
fn what_has_no_profile_is_not_asked_to_be_deleted() {
    let mut bare = link("docker0", Kind::Bridge, LinkState::Connected);
    bare.profile = None;
    let mut panel = ready(vec![bare], vec![]);
    press(&mut panel, &[KeyCode::Char('x')]);
    assert!(!panel.captures_text());
}

#[test]
fn a_command_that_finishes_clears_the_wait_and_a_failure_is_told() {
    let mut panel = two();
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
fn a_full_queue_says_so_instead_of_waiting() {
    let mut panel = two();
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, &[KeyCode::Enter]);
    }
    assert!(panel.notice.is_some());
}

#[test]
fn the_help_lists_every_key() {
    let groups = two().shortcuts();
    let keys: Vec<&str> = groups
        .iter()
        .flat_map(|g| g.shortcuts.iter())
        .map(|s| s.keys.as_str())
        .collect();
    for wanted in ["j/k", "Enter/c", "n", "v", "e", "x", "d"] {
        assert!(keys.contains(&wanted), "{wanted}");
    }
}

#[test]
fn messages_that_are_not_ours_are_ignored() {
    let mut panel = two();
    panel.apply(Box::new("not a message"));
    assert!(matches!(panel.status, Load::Ready(_)));
}
