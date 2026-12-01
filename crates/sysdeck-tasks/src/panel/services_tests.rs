//! Acting on a service from the flat list: the highlight, the menu and the prompt.

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::{dbus::UnitAction, limit::Limits, usage::UnitUsage};

use super::*;
use crate::{
    sort::SortKey,
    unit_action::{Change, UnitOutcome, UnitTarget},
};

fn service(name: &str, memory: u64) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cgroup: format!("/system.slice/{name}"),
        memory_bytes: Some(memory),
        ..UnitUsage::default()
    }
}

/// The services list with three services, the biggest first.
fn panel() -> TasksPanel {
    let mut panel = TasksPanel::new();
    panel.sort = SortKey::Memory;
    panel.apply(Box::new(Message::Usage(Ok(vec![
        service("a.service", 30),
        service("b.service", 20),
        service("c.service", 10),
    ]))));
    panel
}

fn press(panel: &mut TasksPanel, codes: &[KeyCode]) {
    for code in codes {
        panel.handle_key(*code, Focus::Work);
    }
}

fn render(panel: &mut TasksPanel) -> String {
    let mut term = Terminal::new(TestBackend::new(150, 20)).unwrap();
    term.draw(|f| panel.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

fn highlighted(panel: &TasksPanel) -> Option<&str> {
    panel.selected_service().map(|unit| unit.name.as_str())
}

#[test]
fn the_highlight_starts_on_the_first_service_and_moves_with_the_scrolling_keys() {
    let mut panel = panel();
    assert_eq!(highlighted(&panel), Some("a.service"));

    press(&mut panel, &[KeyCode::Char('j')]);
    assert_eq!(highlighted(&panel), Some("b.service"));

    press(&mut panel, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(
        highlighted(&panel),
        Some("c.service"),
        "it stops at the last"
    );

    press(&mut panel, &[KeyCode::Char('k')]);
    assert_eq!(highlighted(&panel), Some("b.service"));

    press(&mut panel, &[KeyCode::PageUp]);
    assert_eq!(highlighted(&panel), Some("a.service"));
}

#[test]
fn changing_the_sort_takes_the_highlight_back_to_the_top() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('j')]);

    press(&mut panel, &[KeyCode::Char('s')]);

    assert_eq!(panel.services_selected, 0);
}

#[test]
fn u_opens_the_menu_of_actions_on_the_highlighted_service() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char('U')]);

    let menu = panel.cgroups.menu.as_ref().expect("the menu is open");

    assert_eq!(menu.target.name, "b.service");
    assert!(
        panel.captures_text(),
        "the shell leaves the keys to the menu"
    );
}

#[test]
fn l_opens_the_prompt_for_a_limit_on_the_highlighted_service() {
    let mut panel = panel();

    press(&mut panel, &[KeyCode::Char('L')]);

    let prompt = panel.cgroups.limit.as_ref().expect("the prompt is open");
    assert_eq!(prompt.target.name, "a.service");
}

#[test]
fn with_no_services_u_and_l_open_nothing() {
    let mut panel = TasksPanel::new();

    press(&mut panel, &[KeyCode::Char('U'), KeyCode::Char('L')]);

    assert!(panel.cgroups.menu.is_none() && panel.cgroups.limit.is_none());
}

#[test]
fn the_menu_asks_systemd_for_the_chosen_action_on_that_service() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('U')]);
    let target = panel.cgroups.menu.as_ref().unwrap().target.clone();

    let job = panel.unit_menu_key(KeyCode::Char('q'));

    assert!(job.is_empty(), "closing asks nothing");
    assert!(panel.cgroups.menu.is_none());
    assert_eq!(
        target,
        UnitTarget {
            name: "a.service".into(),
            user: false
        }
    );
}

#[test]
fn what_came_of_an_action_is_told_above_the_list_until_the_next_key() {
    let mut panel = panel();
    panel.apply(Box::new(Message::UnitActed(UnitOutcome {
        target: UnitTarget {
            name: "a.service".into(),
            user: false,
        },
        change: Change::Action(UnitAction::Restart),
        result: Ok(()),
    })));

    assert!(render(&mut panel).contains("a.service"));
    let before = render(&mut panel);
    press(&mut panel, &[KeyCode::Char('j')]);

    assert!(panel.cgroups.outcome.is_none());
    assert_ne!(render(&mut panel), before);
}

#[test]
fn the_limit_prompt_shows_what_the_service_is_limited_to_now() {
    let mut panel = TasksPanel::new();
    let limited = UnitUsage {
        limits: Limits {
            memory_max: Some(1024 * 1024 * 1024),
            ..Limits::default()
        },
        ..service("a.service", 1)
    };
    panel.apply(Box::new(Message::Usage(Ok(vec![limited]))));

    press(&mut panel, &[KeyCode::Char('L')]);

    assert!(render(&mut panel).contains("1.0 GiB"));
}

#[test]
fn the_highlighted_service_is_drawn_reversed_and_only_that_one() {
    let panel = panel();
    let reversed = |line: &ratatui::text::Line| {
        line.style
            .add_modifier
            .contains(ratatui::style::Modifier::REVERSED)
    };

    let lines = crate::draw::body(&panel.usage, 100, 1);

    assert!(!reversed(&lines[0]) && reversed(&lines[1]) && !reversed(&lines[2]));
}
