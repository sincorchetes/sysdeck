use super::*;
use crate::notice::Level;
use sysdeck_libvirt::{Call, DomainState, FakeHypervisor, World, WorldDomain};
use sysdeck_machine_spec::Connection;
use tokio::sync::mpsc;

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&WorldDomain::sample(index).raw.uuid).unwrap()
}

/// A panel over two machines (the first shut off) that has already read them.
fn loaded() -> (MachinesPanel, Arc<FakeHypervisor>) {
    let hypervisor = Arc::new(FakeHypervisor::new(Connection::Session, World::sample(2)));
    let mut panel = MachinesPanel::new(hypervisor.clone());
    panel.apply(Box::new(Reply::List(hypervisor.list_domains())));
    (panel, hypervisor)
}

async fn run(panel: &mut MachinesPanel, jobs: Vec<Job>) {
    let (tx, mut rx) = mpsc::channel(8);
    for job in jobs {
        job.into_future(tx.clone()).await;
    }
    drop(tx);
    while let Some(update) = rx.recv().await {
        let tagged = update.message.downcast::<crate::work::Tagged>().unwrap();
        panel.apply(Box::new(tagged.reply));
    }
}

fn press(panel: &mut MachinesPanel, key: char) -> Vec<Job> {
    panel.handle_key(KeyCode::Char(key), Focus::Work)
}

fn changes(hv: &FakeHypervisor) -> Vec<Call> {
    hv.calls().into_iter().filter(Call::changes).collect()
}

fn state_of(panel: &MachinesPanel, index: usize) -> DomainState {
    panel
        .list()
        .iter()
        .find(|m| m.uuid() == uuid(index))
        .unwrap()
        .state()
}

#[tokio::test]
async fn s_starts_the_chosen_machine_and_the_list_shows_it_running() {
    let (mut panel, hv) = loaded();
    let jobs = press(&mut panel, 's');
    assert_eq!(jobs.len(), 1);
    run(&mut panel, jobs).await;
    assert_eq!(state_of(&panel, 0), DomainState::Running);
    assert_eq!(state_of(&panel, 1), DomainState::ShutOff);
    assert_eq!(changes(&hv), [Call::Act(uuid(0), Action::Start)]);
    let notice = panel.notice.as_ref().unwrap();
    assert_eq!(notice.level, Level::Good);
}

#[tokio::test]
async fn each_key_asks_for_its_action() {
    let (mut panel, hv) = loaded();
    for (key, then) in [
        ('s', DomainState::Running),
        ('p', DomainState::Paused),
        ('u', DomainState::Running),
        ('b', DomainState::Running),
        ('d', DomainState::ShutOff),
    ] {
        let jobs = press(&mut panel, key);
        run(&mut panel, jobs).await;
        assert_eq!(state_of(&panel, 0), then, "after {key}");
    }
    let wanted = [
        Action::Start,
        Action::Suspend,
        Action::Resume,
        Action::Reboot,
        Action::Shutdown,
    ];
    let seen: Vec<_> = changes(&hv);
    assert_eq!(seen, wanted.map(|a| Call::Act(uuid(0), a)));
}

#[test]
fn an_action_that_makes_no_sense_for_the_state_on_screen_asks_for_nothing() {
    let (mut panel, hv) = loaded();
    for key in ['d', 'f', 'b', 'p', 'u'] {
        assert!(press(&mut panel, key).is_empty(), "{key}");
        let notice = panel.notice.take().unwrap();
        assert_eq!(notice.level, Level::Bad, "{key}");
        assert!(panel.confirm.is_none(), "{key}");
    }
    assert!(hv.calls().iter().all(|c| !c.changes()));
}

#[tokio::test]
async fn force_off_asks_first_and_only_y_does_it() {
    let (mut panel, hv) = loaded();
    let jobs = press(&mut panel, 's');
    run(&mut panel, jobs).await;
    assert!(press(&mut panel, 'f').is_empty());
    assert!(panel.captures_text());
    let confirm = panel.confirm.as_ref().unwrap();
    assert_eq!(
        (confirm.action, confirm.name.as_str()),
        (Action::ForceOff, "vm0")
    );
    assert!(press(&mut panel, 'x').is_empty());
    assert!(panel.confirm.is_none() && !panel.captures_text());
    assert_eq!(changes(&hv).len(), 1, "only the start");

    press(&mut panel, 'f');
    let jobs = press(&mut panel, 'y');
    assert_eq!(jobs.len(), 1);
    run(&mut panel, jobs).await;
    assert_eq!(state_of(&panel, 0), DomainState::ShutOff);
    assert_eq!(changes(&hv)[1], Call::Act(uuid(0), Action::ForceOff));
}

#[tokio::test]
async fn escape_and_enter_also_cancel_a_question() {
    for code in [KeyCode::Esc, KeyCode::Enter, KeyCode::Char('n')] {
        let (mut panel, hv) = loaded();
        let jobs = press(&mut panel, 's');
        run(&mut panel, jobs).await;
        press(&mut panel, 'f');
        assert!(panel.handle_key(code, Focus::Work).is_empty());
        assert!(panel.confirm.is_none());
        assert_eq!(changes(&hv).len(), 1);
    }
}

#[tokio::test]
async fn a_machine_that_changed_state_since_the_list_is_not_touched() {
    let (mut panel, hv) = loaded();
    let mut world = World::sample(2);
    world.domains[0].raw.state = 1;
    hv.set_world(world);
    let jobs = press(&mut panel, 's');
    run(&mut panel, jobs).await;
    assert!(changes(&hv).is_empty());
    let notice = panel.notice.as_ref().unwrap();
    assert_eq!(notice.level, Level::Bad);
    // The list was read again: it shows what is true now.
    assert_eq!(state_of(&panel, 0), DomainState::Running);
}

async fn open_detail(panel: &mut MachinesPanel) {
    let jobs = panel.handle_key(KeyCode::Enter, Focus::Work);
    run(panel, jobs).await;
}

fn edited_world() -> World {
    let mut world = World::sample(2);
    world.domains[0]
        .xml_inactive
        .extend_from_slice(b"<!-- edited -->");
    world
}

#[tokio::test]
async fn a_definition_that_was_on_screen_and_changed_stops_the_action() {
    let (mut panel, hv) = loaded();
    open_detail(&mut panel).await;
    hv.set_world(edited_world());
    let jobs = press(&mut panel, 's');
    run(&mut panel, jobs).await;
    assert!(changes(&hv).is_empty());
    assert!(panel.notice.as_ref().unwrap().text.contains("changed"));
}

#[tokio::test]
async fn a_definition_that_was_not_on_screen_is_not_pinned() {
    let (mut panel, hv) = loaded();
    hv.set_world(edited_world());
    let jobs = press(&mut panel, 's');
    run(&mut panel, jobs).await;
    assert_eq!(changes(&hv), [Call::Act(uuid(0), Action::Start)]);
}

#[tokio::test]
async fn the_detail_of_another_machine_pins_nothing_of_this_one() {
    let (mut panel, hv) = loaded();
    open_detail(&mut panel).await;
    press(&mut panel, 'j');
    // The detail of the second machine is being read: not yet seen, so its definition is not
    // pinned and an edit of it does not stop the action.
    let mut world = World::sample(2);
    world.domains[1]
        .xml_inactive
        .extend_from_slice(b"<!-- edited -->");
    hv.set_world(world);
    let jobs = press(&mut panel, 's');
    run(&mut panel, jobs).await;
    assert_eq!(changes(&hv), [Call::Act(uuid(1), Action::Start)]);
}

#[tokio::test]
async fn a_toggles_the_autostart_and_warns_when_it_turns_it_on() {
    let (mut panel, hv) = loaded();
    let jobs = press(&mut panel, 'a');
    run(&mut panel, jobs).await;
    assert!(panel.list()[0].autostart());
    assert_eq!(panel.notice.as_ref().unwrap().level, Level::Warn);
    let jobs = press(&mut panel, 'a');
    run(&mut panel, jobs).await;
    assert!(!panel.list()[0].autostart());
    assert_eq!(panel.notice.as_ref().unwrap().level, Level::Good);
    assert_eq!(
        changes(&hv),
        [
            Call::Act(uuid(0), Action::Autostart(true)),
            Call::Act(uuid(0), Action::Autostart(false))
        ]
    );
}

#[test]
fn the_notice_goes_away_with_the_next_key() {
    let (mut panel, _) = loaded();
    press(&mut panel, 'd');
    assert!(panel.notice.is_some());
    press(&mut panel, 'j');
    assert!(panel.notice.is_none());
}

#[test]
fn nothing_is_done_with_no_machine_or_without_the_focus() {
    let (mut panel, hv) = loaded();
    assert!(
        panel
            .handle_key(KeyCode::Char('s'), Focus::Sidebar)
            .is_empty()
    );
    assert!(hv.calls().iter().all(|c| !c.changes()));
    let empty = Arc::new(FakeHypervisor::new(Connection::Session, World::default()));
    let mut none = MachinesPanel::new(empty.clone());
    none.apply(Box::new(Reply::List(empty.list_domains())));
    for key in ['s', 'd', 'f', 'b', 'p', 'u', 'a'] {
        assert!(press(&mut none, key).is_empty(), "{key}");
    }
    assert!(none.notice.is_none() && none.confirm.is_none());
}

#[tokio::test]
async fn a_failed_action_says_why() {
    let hv = Arc::new(FakeHypervisor::absent(
        Connection::Session,
        sysdeck_libvirt::Unavailable::NotRunning,
    ));
    let mut panel = MachinesPanel::new(hv);
    let sample = FakeHypervisor::new(Connection::Session, World::sample(1));
    panel.apply(Box::new(Reply::List(sample.list_domains())));
    let jobs = press(&mut panel, 's');
    run(&mut panel, jobs).await;
    assert_eq!(panel.notice.as_ref().unwrap().level, Level::Bad);
}
