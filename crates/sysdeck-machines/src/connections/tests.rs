use super::*;
use crate::work::{Reply, Request, run};
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_libvirt::{FakeHypervisor, World};

/// Two machines on the session connection and three on the system one, so that what is on screen
/// says which connection it is.
fn machines() -> (Machines, Arc<FakeHypervisor>, Arc<FakeHypervisor>) {
    let session = Arc::new(FakeHypervisor::new(Connection::Session, World::sample(2)));
    let system = Arc::new(FakeHypervisor::new(Connection::System, World::sample(3)));
    let both = Machines::new(session.clone(), system.clone());
    (both, session, system)
}

fn screen(panel: &mut Machines) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(150, 8)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn answer(panel: &mut Machines, hypervisor: &FakeHypervisor) {
    let reply = run(hypervisor, Request::List);
    let connection = hypervisor.connection();
    panel.apply(Box::new(Tagged { connection, reply }));
}

fn press(panel: &mut Machines, key: char) -> Vec<Job> {
    panel.handle_key(KeyCode::Char(key), Focus::Work)
}

#[test]
fn the_session_connection_is_shown_first_and_the_other_is_not_read() {
    let (mut panel, session, system) = machines();
    assert!(panel.session.is_live());
    assert!(!panel.system.is_live());
    answer(&mut panel, &session);
    let text = screen(&mut panel);
    assert!(text.contains("session connection"), "{text}");
    assert!(text.contains("vm1") && !text.contains("vm2"), "{text}");
    assert!(system.calls().is_empty());
}

#[test]
fn c_changes_the_connection_and_each_keeps_its_own_machines() {
    let (mut panel, session, system) = machines();
    answer(&mut panel, &session);
    let jobs = press(&mut panel, 'c');
    assert_eq!(
        jobs.len(),
        1,
        "the connection that arrives starts to be read"
    );
    assert!(panel.system.is_live() && !panel.session.is_live());
    answer(&mut panel, &system);
    let text = screen(&mut panel);
    assert!(text.contains("system connection"), "{text}");
    assert!(text.contains("vm2"), "{text}");
    press(&mut panel, 'c');
    let text = screen(&mut panel);
    assert!(
        text.contains("session connection") && !text.contains("vm2"),
        "{text}"
    );
    assert!(panel.session.is_live() && !panel.system.is_live());
}

#[test]
fn an_answer_goes_to_the_connection_that_was_asked_and_never_to_the_other() {
    let (mut panel, session, system) = machines();
    press(&mut panel, 'c');
    // A slow answer of the session connection arrives while the system one is on screen.
    answer(&mut panel, &session);
    let text = screen(&mut panel);
    assert!(!text.contains("vm0"), "{text}");
    answer(&mut panel, &system);
    press(&mut panel, 'c');
    let text = screen(&mut panel);
    assert!(text.contains("vm1") && !text.contains("vm2"), "{text}");
}

#[test]
fn while_a_question_waits_every_key_is_its_answer_and_c_does_not_switch() {
    let (mut panel, session, _) = machines();
    let mut world = World::sample(2);
    world.domains[0].raw.state = 1;
    session.set_world(world);
    answer(&mut panel, &session);
    press(&mut panel, 'f');
    assert!(panel.captures_text());
    let jobs = press(&mut panel, 'c');
    assert!(jobs.is_empty(), "no act was sent, and nothing was switched");
    assert!(panel.session.is_live() && !panel.system.is_live());
    assert!(!panel.captures_text(), "the question was answered");
}

#[test]
fn c_is_among_the_shortcuts_and_in_the_help() {
    let (panel, _, _) = machines();
    let keys: Vec<String> = panel
        .shortcuts()
        .iter()
        .flat_map(|group| group.shortcuts.iter().map(|s| s.keys.clone()))
        .collect();
    assert!(keys.iter().any(|k| k == "c"), "{keys:?}");
    assert!(panel.help().contains("c: connection"));
}

#[test]
fn a_message_that_is_not_tagged_is_ignored() {
    let (mut panel, session, _) = machines();
    panel.apply(Box::new(Reply::List(session.list_domains())));
    let text = screen(&mut panel);
    assert!(text.contains("Reading"), "{text}");
}

#[test]
fn the_panel_has_its_name_and_icon_and_opens_by_reading_the_connection_on_screen() {
    let (mut panel, _, _) = machines();
    rust_i18n::set_locale("en-US");
    assert_eq!(panel.id(), ID);
    assert_eq!(panel.title(), "Machines");
    assert_eq!(panel.icon(), "\u{f2d2}");
    let jobs = panel.on_open();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].panel(), ID);
}
