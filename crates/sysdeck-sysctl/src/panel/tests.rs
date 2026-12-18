use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::sysctl::{builtin, profiles::BUILTIN};

use super::*;
use crate::{machine::Machine, store::Seen};

/// The shipped profiles and one of the user's, `mine`, last.
fn loaded(declarative: bool) -> SysctlPanel {
    let mut panel = SysctlPanel {
        declarative,
        ..SysctlPanel::default()
    };
    let mut profiles = job::profiles(None);
    profiles.push(Profile {
        name: "mine".into(),
        builtin: false,
        settings: builtin("laptop").unwrap(),
        seen: Some(Seen::of("listed")),
    });
    let mut machine = Machine::default();
    machine.values.insert("vm.swappiness".into(), "60".into());
    machine
        .overridden
        .insert("vm.swappiness".into(), "99-x.conf".into());
    panel.apply(Box::new(Snapshot {
        profiles,
        machine,
        note: None,
    }));
    panel
}

fn press(panel: &mut SysctlPanel, keys: &str) -> usize {
    keys.chars()
        .map(|c| {
            let code = match c {
                '\n' => KeyCode::Enter,
                c => KeyCode::Char(c),
            };
            panel.handle_key(code, Focus::Work).len()
        })
        .sum()
}

fn on_mine(declarative: bool) -> SysctlPanel {
    let mut panel = loaded(declarative);
    press(&mut panel, &"j".repeat(BUILTIN.len()));
    panel
}

fn asked(panel: &SysctlPanel) -> &Request {
    match &panel.modal {
        Some(Modal::Confirm(_, request)) => request,
        _ => panic!("no question"),
    }
}

fn screen(panel: &mut SysctlPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let cells = terminal.backend().buffer().content();
    cells.iter().map(|c| c.symbol()).collect()
}

#[test]
fn a_profile_is_applied_only_after_a_yes() {
    let mut panel = loaded(false);
    assert_eq!(press(&mut panel, "a"), 0);
    assert!(matches!(asked(&panel), Request::Apply(name, _) if name == "laptop"));
    assert_eq!(press(&mut panel, "y"), 1);
    assert!(panel.busy);
    assert_eq!(press(&mut panel, "a"), 0);
    assert!(panel.modal.is_none());
}

#[test]
fn a_declarative_system_applies_nothing_and_shows_its_lines() {
    let mut panel = loaded(true);
    press(&mut panel, "a");
    assert!(panel.modal.is_none() && panel.note.is_some());
    assert!(panel.nixos().unwrap().contains("boot.kernel.sysctl"));
    assert_eq!(loaded(false).nixos(), None);
}

#[test]
fn the_profiles_of_sysdeck_are_not_changed() {
    let mut panel = loaded(false);
    press(&mut panel, "\ns");
    assert!(panel.modal.is_none() && panel.note.is_some());
    press(&mut panel, "x");
    assert!(panel.modal.is_none());
}

#[test]
fn a_setting_is_added_only_if_it_is_allowed() {
    let mut panel = on_mine(false);
    press(&mut panel, "\ns");
    assert_eq!(press(&mut panel, "kernel.modprobe=/x\n"), 0);
    assert!(panel.modal.is_some() && panel.note.is_some());
    let mut panel = on_mine(false);
    press(&mut panel, "\ns");
    assert_eq!(press(&mut panel, "vm.swappiness=5\n"), 1);
}

#[test]
fn removing_a_setting_and_deleting_a_profile_ask_first() {
    let mut panel = on_mine(false);
    press(&mut panel, "x");
    // What is asked carries the profile as it was listed, to be compared when it is done.
    let listed = Some(Seen::of("listed"));
    assert_eq!(
        asked(&panel),
        &Request::Delete("mine".into(), listed.clone())
    );
    press(&mut panel, "n\nx");
    let Request::Save(name, settings, seen) = asked(&panel) else {
        panic!("not a save");
    };
    assert_eq!((name.as_str(), seen), ("mine", &listed));
    assert_eq!(settings.len(), builtin("laptop").unwrap().len() - 1);
}

#[test]
fn a_new_profile_copies_the_one_under_the_cursor_and_needs_a_free_name() {
    let mut panel = loaded(false);
    press(&mut panel, "n");
    assert_eq!(press(&mut panel, "mine\n"), 0);
    assert!(panel.note.is_some());
    let mut panel = loaded(false);
    press(&mut panel, "n");
    assert_eq!(press(&mut panel, "quiet\n"), 1);
}

#[test]
fn clearing_writes_nothing_and_the_screen_says_what_differs() {
    let mut panel = loaded(false);
    press(&mut panel, "c");
    assert!(matches!(asked(&panel), Request::Apply(_, s) if s.is_empty()));
    press(&mut panel, "n");
    press(&mut panel, "\n");
    let shown = screen(&mut panel);
    assert!(shown.contains("vm.swappiness = 30"), "{shown}");
    assert!(shown.contains("99-x.conf"), "{shown}");
    panel.handle_key(KeyCode::Esc, Focus::Work);
    assert!(screen(&mut panel).contains("server-kubernetes"));
}
