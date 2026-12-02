use std::sync::Arc;

use sysdeck_core::{
    dbus::UnitState,
    unit_file::{NewUnit, When},
    units::ServiceEntry,
};

use super::*;
use crate::job::tests_support::Fake;

pub(crate) fn service(name: &str, active: UnitState, enabled: Option<&str>) -> ServiceEntry {
    ServiceEntry {
        name: name.into(),
        description: format!("The {name} daemon"),
        load: "loaded".into(),
        active,
        sub: "running".into(),
        enabled: enabled.map(str::to_owned),
        user: true,
    }
}

pub(crate) fn panel() -> ServicesPanel {
    let mut panel = ServicesPanel::with(Arc::new(Fake::default()));
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot {
        services: vec![
            service("broken.service", UnitState::Failed, Some("enabled")),
            service("sshd.service", UnitState::Active, Some("enabled")),
            service("cups.service", UnitState::Inactive, Some("disabled")),
            service("evil.service", UnitState::Inactive, Some("masked")),
        ],
        timers: vec![],
        ..Snapshot::default()
    }))));
    panel
}

fn press(panel: &mut ServicesPanel, code: KeyCode) {
    panel.handle_key(code, Focus::Work);
}

fn type_text(panel: &mut ServicesPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

fn sent(panel: &mut ServicesPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

fn names(panel: &ServicesPanel) -> Vec<String> {
    panel.visible().iter().map(|s| s.name.clone()).collect()
}

#[test]
fn the_cursor_moves_and_stays_on_its_service_when_new_readings_come() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.current().unwrap().name, "sshd.service");
    panel.apply(Box::new(Message::Snapshot(Ok(panel
        .snapshot
        .clone()
        .unwrap()))));
    assert_eq!(panel.current().unwrap().name, "sshd.service");
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.current().unwrap().name, "evil.service");
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.current().unwrap().name, "broken.service");
}

#[test]
fn f_goes_through_the_filters_and_back_to_all() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(names(&panel), ["sshd.service"]);
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(names(&panel), ["broken.service"]);
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(names(&panel), ["broken.service", "sshd.service"]);
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(names(&panel), ["cups.service"]);
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(names(&panel).len(), 4);
}

#[test]
fn the_search_takes_every_key_and_matches_names_and_descriptions() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('/'));
    assert!(panel.captures_text());
    type_text(&mut panel, "SSH");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(names(&panel), ["sshd.service"]);
    press(&mut panel, KeyCode::Char('/'));
    for _ in 0..3 {
        press(&mut panel, KeyCode::Backspace);
    }
    type_text(&mut panel, "cups.service");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(names(&panel), ["cups.service"]);
    press(&mut panel, KeyCode::Char('/'));
    press(&mut panel, KeyCode::Esc);
    assert_eq!(
        names(&panel),
        ["cups.service"],
        "giving up keeps the search"
    );
}

#[test]
fn what_interrupts_something_asks_first_and_only_a_yes_sends_it() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.captures_text());
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('n'));
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('x'));
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(
        sent(&mut panel),
        [Command::Control {
            unit: "broken.service".into(),
            action: UnitAction::Stop,
            user: true
        }]
    );
}

#[test]
fn reloading_and_enabling_interrupt_nothing_and_are_sent_at_once() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('l'));
    press(&mut panel, KeyCode::Char('e'));
    assert_eq!(
        sent(&mut panel),
        [
            Command::Control {
                unit: "broken.service".into(),
                action: UnitAction::Reload,
                user: true
            },
            Command::Enablement {
                unit: "broken.service".into(),
                change: Enablement::Enable,
                user: true
            },
        ]
    );
}

#[test]
fn disabling_and_masking_ask_and_m_on_a_masked_unit_unmasks_it() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('d'));
    press(&mut panel, KeyCode::Char('y'));
    press(&mut panel, KeyCode::Char('m'));
    press(&mut panel, KeyCode::Char('y'));
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Char('m'));
    assert_eq!(
        sent(&mut panel),
        [
            Command::Enablement {
                unit: "broken.service".into(),
                change: Enablement::Disable,
                user: true
            },
            Command::Enablement {
                unit: "broken.service".into(),
                change: Enablement::Mask,
                user: true
            },
            Command::Enablement {
                unit: "evil.service".into(),
                change: Enablement::Unmask,
                user: true
            },
        ]
    );
}

#[test]
fn a_masked_unit_cannot_be_enabled_and_an_unloaded_one_cannot_be_stopped() {
    let mut panel = panel();
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Char('e'));
    assert!(sent(&mut panel).is_empty());
    assert!(
        panel
            .notice
            .as_ref()
            .is_some_and(|(m, ok)| !ok && m.contains("masked"))
    );
    let mut panel = ServicesPanel::with(Arc::new(Fake::default()));
    let mut only = service("z.service", UnitState::Inactive, Some("disabled"));
    only.load = "not-loaded".into();
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot {
        services: vec![only],
        timers: vec![],
        ..Snapshot::default()
    }))));
    press(&mut panel, KeyCode::Char('l'));
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('r'));
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel).len(), 1, "restarting is how it is started");
}

#[test]
fn t_switches_to_the_timers_where_the_service_keys_do_nothing() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('t'));
    assert_eq!(panel.view, View::Timers);
    press(&mut panel, KeyCode::Char('x'));
    assert!(!panel.captures_text());
    press(&mut panel, KeyCode::Char('t'));
    assert_eq!(panel.view, View::Services);
}

#[test]
fn the_answer_of_the_job_is_shown_and_a_read_only_refusal_says_where_it_is_decided() {
    let mut panel = panel();
    panel.apply(Box::new(Message::Done(Ok(None))));
    assert_eq!(panel.notice.as_ref().map(|n| n.1), Some(true));
    panel.apply(Box::new(Message::Done(Err("Read-only file system".into()))));
    let (text, good) = panel.notice.clone().unwrap();
    assert!(!good && text.contains("NixOS"), "{text}");
    press(&mut panel, KeyCode::Char('j'));
    assert!(panel.notice.is_none(), "a new key clears it");
    panel.apply(Box::new(Message::Snapshot(Err("no bus".into()))));
    assert_eq!(panel.error.as_deref(), Some("no bus"));
}

#[test]
fn nothing_is_read_until_the_panel_is_opened_and_keys_from_the_list_are_ignored() {
    let mut panel = panel();
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    panel.handle_key(KeyCode::Char('x'), Focus::Sidebar);
    assert!(!panel.captures_text());
    panel.apply(Box::new("not ours"));
    assert!(panel.snapshot.is_some());
}

#[test]
fn a_full_queue_says_so_instead_of_waiting() {
    let mut panel = panel();
    for _ in 0..QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Char('l'));
    }
    press(&mut panel, KeyCode::Char('l'));
    assert!(panel.notice.as_ref().is_some_and(|(_, ok)| !ok));
}

#[test]
fn the_keys_are_in_the_help() {
    let keys: Vec<String> = panel()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    for wanted in ["j/k", "f", "/", "t", "r", "x", "l", "m"] {
        assert!(keys.iter().any(|k| k == wanted), "{wanted}");
    }
}

fn with_both_scopes() -> ServicesPanel {
    let mut panel = ServicesPanel::with(Arc::new(Fake::default()));
    let mut system = service("sshd.service", UnitState::Active, Some("enabled"));
    system.user = false;
    let mut backup = service("backup.service", UnitState::Inactive, Some("disabled"));
    backup.user = true;
    let mut same = service("sshd.service", UnitState::Failed, Some("disabled"));
    same.user = true;
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot {
        services: vec![same, system, backup],
        ..Snapshot::default()
    }))));
    panel
}

#[test]
fn the_users_own_services_come_first_and_u_goes_to_the_systems_then_to_all() {
    let mut panel = with_both_scopes();
    assert_eq!(panel.scope, Scope::User);
    assert_eq!(names(&panel), ["sshd.service", "backup.service"]);
    assert!(panel.visible().iter().all(|s| s.user));
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(panel.scope, Scope::System);
    assert_eq!(names(&panel), ["sshd.service"]);
    assert!(panel.visible().iter().all(|s| !s.user));
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(panel.scope, Scope::All);
    assert_eq!(names(&panel).len(), 3);
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(panel.scope, Scope::User);
}

#[test]
fn a_command_goes_to_the_manager_the_service_belongs_to_and_the_cursor_tells_twins_apart() {
    let mut panel = with_both_scopes();
    press(&mut panel, KeyCode::Char('u'));
    press(&mut panel, KeyCode::Char('u'));
    press(&mut panel, KeyCode::Char('j'));
    assert!(
        !panel.current().unwrap().user,
        "the system's sshd, not the user's"
    );
    press(&mut panel, KeyCode::Char('l'));
    assert_eq!(
        sent(&mut panel),
        [Command::Control {
            unit: "sshd.service".into(),
            action: UnitAction::Reload,
            user: false
        }]
    );
}

fn open_service_form(panel: &mut ServicesPanel) {
    press(panel, KeyCode::Char('n'));
    assert!(panel.captures_text());
}

fn fill(panel: &mut ServicesPanel, text: &str) {
    type_text(panel, text);
    press(panel, KeyCode::Tab);
}

#[test]
fn n_opens_the_form_of_a_service_and_a_good_one_asks_then_is_sent() {
    let mut panel = with_both_scopes();
    open_service_form(&mut panel);
    fill(&mut panel, "sysdeck-zz-mytool");
    fill(&mut panel, "My tool");
    fill(&mut panel, "/bin/sh -c true");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "it asks first");
    press(&mut panel, KeyCode::Char('y'));
    let sent = sent(&mut panel);
    match &sent[..] {
        [
            Command::Create {
                unit: NewUnit::Service(spec),
                start: true,
            },
        ] => {
            assert_eq!(spec.file_name(), "sysdeck-zz-mytool.service");
            assert_eq!(spec.command, "/bin/sh -c true");
            assert!(spec.description == "My tool");
        }
        other => panic!("{other:?}"),
    }
    assert!(!panel.captures_text());
}

#[test]
fn a_form_with_a_mistake_says_it_in_the_row_and_sends_nothing() {
    let mut panel = with_both_scopes();
    open_service_form(&mut panel);
    fill(&mut panel, "sysdeck-zz-mytool");
    fill(&mut panel, "d");
    fill(&mut panel, "mytool --serve");
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('y'));
    assert!(sent(&mut panel).is_empty());
    assert!(panel.captures_text(), "the form stays open to be fixed");
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
}

#[test]
fn a_timer_for_the_service_of_its_name_is_made_with_the_time_typed() {
    let mut panel = with_both_scopes();
    press(&mut panel, KeyCode::Char('N'));
    fill(&mut panel, "backup");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    for _ in 0.."daily".len() {
        press(&mut panel, KeyCode::Backspace);
    }
    type_text(&mut panel, "Mon *-*-* 08:00");
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('y'));
    match &sent(&mut panel)[..] {
        [
            Command::Create {
                unit: NewUnit::Timer(spec),
                start: true,
            },
        ] => {
            assert_eq!(spec.file_name(), "backup.timer");
            assert_eq!(spec.service(), "backup.service");
            assert_eq!(spec.when, When::Calendar("Mon *-*-* 08:00".into()));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_answer_of_a_made_unit_says_where_it_is() {
    let mut panel = panel();
    panel.apply(Box::new(Message::Done(Ok(Some(
        "/h/.config/systemd/user/a.service".into(),
    )))));
    assert!(
        panel
            .notice
            .as_ref()
            .is_some_and(|(m, ok)| *ok && m.contains("a.service"))
    );
}

fn send_form(panel: &mut ServicesPanel) -> bool {
    press(panel, KeyCode::Enter);
    press(panel, KeyCode::Char('y'));
    !sent(panel).is_empty()
}

#[test]
fn a_program_that_is_not_there_or_a_bad_time_or_a_missing_service_is_refused_in_the_form() {
    let mut panel = with_both_scopes();
    open_service_form(&mut panel);
    fill(&mut panel, "sysdeck-zz-nothing");
    fill(&mut panel, "d");
    fill(&mut panel, "/no/such/program");
    assert!(!send_form(&mut panel), "the program does not exist");
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Esc);
    let mut panel = with_both_scopes();
    press(&mut panel, KeyCode::Char('N'));
    fill(&mut panel, "backup");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    for _ in 0.."daily".len() {
        press(&mut panel, KeyCode::Backspace);
    }
    type_text(&mut panel, "blabla");
    assert!(!send_form(&mut panel), "that is not a calendar time");
    press(&mut panel, KeyCode::Esc);
    let mut panel = with_both_scopes();
    press(&mut panel, KeyCode::Char('N'));
    fill(&mut panel, "sysdeck-zz-lonely");
    assert!(
        !send_form(&mut panel),
        "there is no service of that name to start"
    );
}

#[test]
fn a_name_the_manager_already_lists_is_refused_in_the_form() {
    let mut panel = with_both_scopes();
    open_service_form(&mut panel);
    fill(&mut panel, "backup");
    fill(&mut panel, "d");
    fill(&mut panel, "/bin/sh -c true");
    assert!(!send_form(&mut panel), "backup.service is listed");
}
