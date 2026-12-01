//! The cgroup tree in the panel: how it is reached, what the keys do in it, how it draws.

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::{
    host::process::{ProcessUsage, RawProcess},
    usage::UnitUsage,
};

use super::*;
use crate::{cgroup_job::CgroupReading, cgroups::Item, scope::Command, sort::SortKey};

fn unit(name: &str, cgroup: &str, memory: u64) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cgroup: cgroup.into(),
        memory_bytes: Some(memory),
        ..UnitUsage::default()
    }
}

fn reading() -> Message {
    Message::Cgroups(Ok(CgroupReading {
        units: vec![
            unit("system.slice", "/system.slice", 300),
            unit("sshd.service", "/system.slice/sshd.service", 20),
            unit("nginx.service", "/system.slice/nginx.service", 40),
            unit("user.slice", "/user.slice", 100),
        ],
        user_manager: true,
    }))
}

/// A panel already showing the tree, with a reading in.
fn panel() -> TasksPanel {
    let mut panel = TasksPanel::new();
    panel.handle_key(KeyCode::Char('c'), Focus::Work);
    panel.apply(Box::new(reading()));
    panel.cgroups.sort = SortKey::Memory;
    panel
}

fn press(panel: &mut TasksPanel, codes: &[KeyCode]) {
    for code in codes {
        assert!(panel.handle_key(*code, Focus::Work).is_empty(), "{code:?}");
    }
}

fn render(panel: &mut TasksPanel) -> String {
    let mut term = Terminal::new(TestBackend::new(150, 20)).unwrap();
    term.draw(|f| panel.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

/// The names of the units and the pids of the processes, in the order they are drawn.
fn shown(panel: &TasksPanel) -> Vec<String> {
    let processes = crate::cgroups::listed(&panel.processes.list);
    panel
        .cgroups
        .rows(processes)
        .iter()
        .map(|row| match row.item {
            Item::Unit(unit) => unit.name.clone(),
            Item::Process(usage) => format!("pid {}", usage.process.pid),
        })
        .collect()
}

/// The processes `bash` (7) in `user.slice` and `sshd` (9) in its service.
fn with_processes(panel: &mut TasksPanel) {
    let in_cgroup = |pid, name: &str, cgroup: &str| ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            parent: 1,
            name: name.into(),
            cgroup: cgroup.into(),
            ..RawProcess::default()
        },
        cpu_percent: Some(1.0),
    };
    let list = vec![
        in_cgroup(7, "bash", "/user.slice"),
        in_cgroup(9, "sshd", "/system.slice/sshd.service"),
    ];
    panel.apply(Box::new(Message::Processes(Ok(list))));
}

#[test]
fn c_shows_the_tree_and_starts_reading_it_only_the_first_time() {
    let mut panel = TasksPanel::new();

    let first = panel.handle_key(KeyCode::Char('c'), Focus::Work);

    assert_eq!(panel.view, View::Cgroups);
    assert_eq!(first.len(), 1);
    assert_eq!(panel.cgroups.list, Load::Loading);

    panel.handle_key(KeyCode::Char('c'), Focus::Work);
    assert_eq!(panel.view, View::Services, "c again goes back");
    let again = panel.handle_key(KeyCode::Char('c'), Focus::Work);
    assert_eq!(panel.view, View::Cgroups);
    assert!(again.is_empty(), "the reading is already going");
}

#[test]
fn tab_still_takes_turns_between_services_and_processes_and_leaves_the_tree_for_the_services() {
    let mut panel = TasksPanel::new();

    assert!(panel.handle_key(KeyCode::Tab, Focus::Work).is_empty());
    assert_eq!(panel.view, View::Processes);
    assert!(panel.handle_key(KeyCode::Tab, Focus::Work).is_empty());
    assert_eq!(panel.view, View::Services);

    panel.handle_key(KeyCode::Char('c'), Focus::Work);
    assert_eq!(panel.view, View::Cgroups);
    assert!(panel.handle_key(KeyCode::Tab, Focus::Work).is_empty());
    assert_eq!(panel.view, View::Services);
}

#[test]
fn a_reading_fills_the_tree_and_an_error_replaces_it() {
    let mut panel = panel();
    assert_eq!(
        shown(&panel),
        [
            "system.slice",
            "nginx.service",
            "sshd.service",
            "user.slice"
        ]
    );

    panel.apply(Box::new(Message::Cgroups(Err("no bus".into()))));

    assert_eq!(panel.cgroups.list, Load::Failed("no bus".into()));
    assert!(render(&mut panel).contains("Could not read the cgroups: no bus"));
}

#[test]
fn the_keys_move_the_highlight_and_enter_folds_what_is_under_it() {
    let mut panel = panel();

    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        shown(&panel),
        ["system.slice", "user.slice"],
        "system.slice is folded"
    );

    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char(' ')]);
    assert_eq!(panel.cgroups.selected, 1);
    assert_eq!(
        shown(&panel).len(),
        2,
        "user.slice has nothing inside to fold"
    );

    press(&mut panel, &[KeyCode::Char('k'), KeyCode::Enter]);
    assert_eq!(shown(&panel).len(), 4, "unfolded again");
}

#[test]
fn s_changes_what_the_tree_is_sorted_by_and_goes_back_to_the_top() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('j')]);

    press(&mut panel, &[KeyCode::Char('s')]);

    assert_eq!(panel.cgroups.sort, SortKey::Memory.next());
    assert_eq!(panel.cgroups.selected, 0);
    assert_eq!(panel.sort, SortKey::default(), "the services keep theirs");
}

#[test]
fn t_goes_to_the_tree_of_processes() {
    let mut panel = panel();

    press(&mut panel, &[KeyCode::Char('t')]);

    assert_eq!(panel.view, View::Processes);
    assert!(panel.processes.tree);
}

#[test]
fn the_tree_has_its_own_help() {
    let mut panel = panel();
    assert!(panel.help().contains("Enter: fold/details"));
    assert!(panel.help().contains("L: limits"));

    panel.handle_key(KeyCode::Char('c'), Focus::Work);
    assert!(
        panel.help().contains("Tab: services/processes"),
        "back on the services"
    );
}

#[test]
fn the_tree_is_drawn_with_its_columns() {
    let mut panel = panel();

    let out = render(&mut panel);

    assert!(out.contains("UNIT"), "{out}");
    assert!(out.contains("▾ system.slice"), "{out}");
    assert!(out.contains("    nginx.service"), "{out}");
    assert!(out.contains("4 cgroups"), "{out}");
}

#[test]
fn keys_do_nothing_when_the_work_area_does_not_have_the_focus() {
    let mut panel = TasksPanel::new();

    let jobs = panel.handle_key(KeyCode::Char('c'), Focus::Sidebar);

    assert!(jobs.is_empty());
    assert_eq!(panel.view, View::Services);
}

#[test]
fn a_long_tree_scrolls_to_keep_the_highlight_in_view() {
    let mut panel = TasksPanel::new();
    panel.handle_key(KeyCode::Char('c'), Focus::Work);
    let units = (0..60)
        .map(|n| unit(&format!("u{n:02}.service"), &format!("/u{n:02}.service"), n))
        .collect();
    panel.apply(Box::new(Message::Cgroups(Ok(CgroupReading {
        units,
        user_manager: true,
    }))));
    panel.cgroups.sort = SortKey::Name;

    press(&mut panel, &[KeyCode::PageDown; 4]);
    let out = render(&mut panel);

    assert!(
        out.contains("u40.service") || out.contains("u41.service"),
        "{out}"
    );
    assert!(!out.contains("u00.service"), "{out}");
}

mod actions;
mod filter;
mod limits;
mod processes;
mod rates;
mod units;
