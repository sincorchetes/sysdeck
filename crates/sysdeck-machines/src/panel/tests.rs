use super::*;
use sysdeck_libvirt::{FakeHypervisor, Unavailable, World, WorldDomain};
use sysdeck_machine_spec::Connection;
use tokio::sync::mpsc;

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&WorldDomain::sample(index).raw.uuid).unwrap()
}

/// A panel over `count` machines that has already read them.
fn loaded(count: usize) -> MachinesPanel {
    let hypervisor = Arc::new(FakeHypervisor::new(
        Connection::Session,
        World::sample(count),
    ));
    let mut panel = MachinesPanel::new(hypervisor.clone());
    panel.apply(Box::new(Reply::List(hypervisor.list_domains())));
    panel
}

/// Runs the jobs the panel asked for and gives back what they reported.
async fn replies(jobs: Vec<Job>) -> Vec<Reply> {
    let (tx, mut rx) = mpsc::channel(8);
    for job in jobs {
        job.into_future(tx.clone()).await;
    }
    drop(tx);
    let mut replies = Vec::new();
    while let Some(update) = rx.recv().await {
        replies.push(
            update
                .message
                .downcast::<crate::work::Tagged>()
                .unwrap()
                .reply,
        );
    }
    replies
}

fn press(panel: &mut MachinesPanel, code: KeyCode) -> Vec<Job> {
    panel.handle_key(code, Focus::Work)
}

#[test]
fn the_first_machine_is_chosen_when_the_list_arrives() {
    let panel = loaded(3);
    assert_eq!(panel.cursor(), Some(0));
    assert_eq!(panel.chosen, Some(uuid(0)));
    let empty = loaded(0);
    assert_eq!(empty.cursor(), None);
    assert_eq!(empty.chosen, None);
}

#[test]
fn the_cursor_moves_inside_the_list_and_stops_at_its_ends() {
    let mut panel = loaded(3);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.cursor(), Some(2));
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.cursor(), Some(2));
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.cursor(), Some(0));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor(), Some(0));
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.cursor(), Some(2));
    press(&mut panel, KeyCode::PageUp);
    assert_eq!(panel.cursor(), Some(0));
    press(&mut panel, KeyCode::PageDown);
    assert_eq!(panel.cursor(), Some(2));
    press(&mut panel, KeyCode::Char('k'));
    assert_eq!(panel.cursor(), Some(1));
}

#[test]
fn a_page_is_ten_rows() {
    let mut panel = loaded(25);
    press(&mut panel, KeyCode::PageDown);
    assert_eq!(panel.cursor(), Some(10));
    press(&mut panel, KeyCode::PageDown);
    press(&mut panel, KeyCode::PageUp);
    assert_eq!(panel.cursor(), Some(10));
}

#[test]
fn keys_do_nothing_while_the_sidebar_has_the_focus() {
    let mut panel = loaded(3);
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.cursor(), Some(0));
    assert!(panel.handle_key(KeyCode::Enter, Focus::Sidebar).is_empty());
    assert!(panel.open.is_none());
}

#[test]
fn an_unknown_key_does_nothing() {
    let mut panel = loaded(2);
    assert!(press(&mut panel, KeyCode::Char('x')).is_empty());
    assert_eq!(panel.cursor(), Some(0));
}

#[tokio::test]
async fn enter_opens_the_detail_of_the_chosen_machine_and_enter_again_closes_it() {
    let mut panel = loaded(2);
    press(&mut panel, KeyCode::Char('j'));
    let jobs = press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.open.as_ref().map(|o| o.uuid), Some(uuid(1)));
    for reply in replies(jobs).await {
        panel.apply(Box::new(reply));
    }
    let open = panel.open.as_ref().unwrap();
    assert!(
        matches!(open.read, Some(Ok(Read::Shown(_)))),
        "{:?}",
        open.read
    );
    assert!(press(&mut panel, KeyCode::Enter).is_empty());
    assert!(panel.open.is_none());
}

#[tokio::test]
async fn an_open_detail_follows_the_cursor() {
    let mut panel = loaded(3);
    press(&mut panel, KeyCode::Enter);
    let jobs = press(&mut panel, KeyCode::Char('j'));
    assert_eq!(jobs.len(), 1);
    assert_eq!(panel.open.as_ref().map(|o| o.uuid), Some(uuid(1)));
    assert!(panel.open.as_ref().unwrap().read.is_none());
    let replies = replies(jobs).await;
    assert!(matches!(&replies[0], Reply::Detail(u, Ok(_)) if *u == uuid(1)));
    assert!(press(&mut panel, KeyCode::Home).len() == 1);
    assert_eq!(panel.open.as_ref().map(|o| o.uuid), Some(uuid(0)));
}

#[test]
fn moving_without_a_detail_open_asks_for_nothing() {
    let mut panel = loaded(3);
    assert!(press(&mut panel, KeyCode::Char('j')).is_empty());
    assert!(press(&mut panel, KeyCode::End).is_empty());
    assert!(press(&mut panel, KeyCode::End).is_empty());
}

#[test]
fn a_detail_that_arrives_late_for_another_machine_is_dropped() {
    let mut panel = loaded(3);
    press(&mut panel, KeyCode::Enter);
    panel.apply(Box::new(Reply::Detail(uuid(2), Ok(Read::Unreadable))));
    assert!(panel.open.as_ref().unwrap().read.is_none());
    panel.apply(Box::new(Reply::Detail(uuid(0), Ok(Read::Unreadable))));
    assert!(matches!(
        panel.open.as_ref().unwrap().read,
        Some(Ok(Read::Unreadable))
    ));
}

#[test]
fn the_cursor_keeps_its_machine_when_the_list_changes() {
    let mut panel = loaded(3);
    press(&mut panel, KeyCode::End);
    let mut world = World::sample(4);
    world.domains.remove(0);
    let hv = FakeHypervisor::new(Connection::Session, world);
    panel.apply(Box::new(Reply::List(hv.list_domains())));
    assert_eq!(panel.chosen, Some(uuid(2)));
    assert_eq!(panel.cursor(), Some(1));
}

#[test]
fn when_the_chosen_machine_is_gone_the_first_is_chosen_and_the_detail_closes() {
    let mut panel = loaded(3);
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Enter);
    let hv = FakeHypervisor::new(Connection::Session, World::sample(2));
    panel.apply(Box::new(Reply::List(hv.list_domains())));
    assert_eq!(panel.chosen, Some(uuid(0)));
    assert!(panel.open.is_none());
}

#[test]
fn a_list_that_fails_is_kept_as_the_failure_and_has_no_rows() {
    let mut panel = loaded(2);
    let error = HvError::Unavailable(Unavailable::NotInstalled);
    panel.apply(Box::new(Reply::List(Err(error.clone()))));
    assert!(matches!(&panel.machines, Some(Err(e)) if *e == error));
    assert!(panel.list().is_empty());
    assert!(press(&mut panel, KeyCode::Char('j')).is_empty());
}

#[test]
fn a_message_that_is_not_ours_is_ignored() {
    let mut panel = loaded(2);
    panel.apply(Box::new(42_u32));
    assert_eq!(panel.list().len(), 2);
}

#[tokio::test]
async fn r_reads_the_list_again_and_the_open_detail_too() {
    let mut panel = loaded(2);
    assert_eq!(press(&mut panel, KeyCode::Char('r')).len(), 1);
    press(&mut panel, KeyCode::Enter);
    let jobs = press(&mut panel, KeyCode::Char('r'));
    assert_eq!(jobs.len(), 2);
    let kinds: Vec<_> = replies(jobs)
        .await
        .into_iter()
        .map(|r| matches!(r, Reply::List(_)))
        .collect();
    assert_eq!(kinds, [true, false]);
}

#[test]
fn the_panel_asks_for_the_list_when_it_is_opened() {
    let mut panel = loaded(1);
    assert_eq!(panel.on_open().len(), 1);
}

#[test]
fn the_help_and_the_shortcuts_are_translated() {
    rust_i18n::set_locale("en-US");
    let panel = loaded(1);
    assert_eq!(panel.title(), "Machines");
    assert!(panel.help().contains("Enter"));
    let groups = panel.shortcuts();
    assert_eq!(groups.len(), 1);
}
