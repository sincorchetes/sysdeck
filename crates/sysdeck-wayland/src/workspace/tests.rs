// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::collections::HashMap;
use std::sync::mpsc::Receiver;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_output::WlOutput, wl_registry::WlRegistry};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};

use super::*;
use crate::testing::workspace::{Script, Spec, Told, start};

/// A program that keeps what it is told.
#[derive(Default)]
struct App {
    workspaces: Vec<Workspace>,
    groups: Vec<Group>,
    names: HashMap<Workspace, String>,
    statuses: HashMap<Workspace, Status>,
    entered: Vec<(Group, Workspace)>,
    outputs: usize,
    left: usize,
    removed_workspaces: usize,
    removed_groups: usize,
    done: usize,
}

impl WorkspaceHandler for App {
    fn workspace_added(&mut self, workspace: &Workspace) {
        self.workspaces.push(workspace.clone());
    }
    fn group_added(&mut self, group: &Group) {
        self.groups.push(group.clone());
    }
    fn workspace_named(&mut self, workspace: &Workspace, name: String) {
        self.names.insert(workspace.clone(), name);
    }
    fn workspace_status(&mut self, workspace: &Workspace, status: Status) {
        self.statuses.insert(workspace.clone(), status);
    }
    fn workspace_removed(&mut self, _: &Workspace) {
        self.removed_workspaces += 1;
    }
    fn group_output_entered(&mut self, _: &Group, _: WlOutput) {
        self.outputs += 1;
    }
    fn group_output_left(&mut self, _: &Group, _: WlOutput) {
        self.outputs = self.outputs.saturating_sub(1);
    }
    fn group_workspace_entered(&mut self, group: &Group, workspace: &Workspace) {
        self.entered.push((group.clone(), workspace.clone()));
    }
    fn group_workspace_left(&mut self, group: &Group, workspace: &Workspace) {
        self.left += 1;
        self.entered
            .retain(|(g, w)| !(g == group && w == workspace));
    }
    fn group_removed(&mut self, _: &Group) {
        self.removed_groups += 1;
    }
    fn done(&mut self) {
        self.done += 1;
    }
}

crate::delegate_workspace!(App);
wayland_client::delegate_noop!(App: ignore WlOutput);

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

struct Setup {
    app: App,
    queue: EventQueue<App>,
    state: Option<WorkspaceState>,
    told: Receiver<Told>,
}

impl Setup {
    fn roundtrip(&mut self) {
        for _ in 0..3 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    fn told(&self) -> Vec<Told> {
        self.told.try_iter().collect()
    }
}

fn spec(name: &str, active: bool) -> Spec {
    Spec {
        name: name.to_owned(),
        active,
        ..Spec::default()
    }
}

fn follow(script: Script) -> Setup {
    let (socket, told) = start(script);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, mut queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    // The output is bound first, so that the group can be put on it.
    let _output: WlOutput = globals.bind(&handle, 1..=4, ()).unwrap();
    let state = Some(WorkspaceState::bind(&globals, &handle).unwrap());
    let mut app = App::default();
    for _ in 0..3 {
        queue.roundtrip(&mut app).unwrap();
    }
    Setup {
        app,
        queue,
        state,
        told,
    }
}

fn two_workspaces() -> Script {
    Script {
        groups: 1,
        workspaces: vec![spec("1", true), spec("2", false)],
        ..Script::default()
    }
}

#[test]
fn the_groups_and_workspaces_come_with_their_names_states_and_places() {
    let setup = follow(two_workspaces());
    let app = &setup.app;
    assert_eq!((app.groups.len(), app.workspaces.len()), (1, 2));
    let names: Vec<_> = app
        .workspaces
        .iter()
        .map(|w| app.names[w].as_str())
        .collect();
    assert_eq!(names, ["1", "2"]);
    assert!(app.statuses[&app.workspaces[0]].active);
    assert!(!app.statuses[&app.workspaces[1]].active);
    assert_eq!(app.entered.len(), 2);
    assert!(app.entered.iter().all(|(group, _)| *group == app.groups[0]));
    assert_eq!(app.outputs, 1);
    assert!(app.done >= 1);
}

#[test]
fn urgent_and_hidden_are_told_apart_from_active() {
    let script = Script {
        groups: 1,
        workspaces: vec![Spec {
            name: "x".into(),
            urgent: true,
            hidden: true,
            ..Spec::default()
        }],
        ..Script::default()
    };
    let setup = follow(script);
    let status = setup.app.statuses[&setup.app.workspaces[0]];
    assert_eq!(
        status,
        Status {
            active: false,
            urgent: true,
            hidden: true
        }
    );
}

#[test]
fn showing_a_workspace_asks_for_it_and_then_commits() {
    let mut setup = follow(two_workspaces());
    let second = setup.app.workspaces[1].clone();
    setup.state.as_ref().unwrap().show(&second);
    setup.roundtrip();
    let told: Vec<_> = setup
        .told()
        .into_iter()
        .filter(|told| matches!(told, Told::Activated(_) | Told::Committed))
        .collect();
    assert_eq!(told, [Told::Activated("2".into()), Told::Committed]);
}

#[test]
fn a_workspace_and_a_group_that_are_removed_are_told_and_destroyed() {
    let mut setup = follow(Script {
        then_remove: true,
        ..two_workspaces()
    });
    setup.roundtrip();
    assert_eq!(
        (setup.app.removed_workspaces, setup.app.removed_groups),
        (1, 1)
    );
    let told = setup.told();
    assert!(
        told.contains(&Told::WorkspaceDestroyed("1".into())),
        "{told:?}"
    );
    assert!(told.contains(&Told::GroupDestroyed), "{told:?}");
}

#[test]
fn a_long_name_is_cut_at_a_letter() {
    let long = "é".repeat(200);
    let setup = follow(Script {
        groups: 1,
        workspaces: vec![spec(&long, false)],
        ..Script::default()
    });
    let name = &setup.app.names[&setup.app.workspaces[0]];
    assert_eq!(name, &"é".repeat(127));
    assert!(name.len() <= LONGEST_NAME);
}

#[test]
fn what_the_compositor_makes_beyond_the_limits_is_destroyed_and_never_told() {
    let script = Script {
        groups: MOST_GROUPS + 6,
        workspaces: (0..MOST_WORKSPACES + 76)
            .map(|n| spec(&n.to_string(), false))
            .collect(),
        then_leave_all: true,
        ..Script::default()
    };
    let mut setup = follow(script);
    setup.roundtrip();
    assert_eq!(setup.app.groups.len(), MOST_GROUPS);
    assert_eq!(setup.app.workspaces.len(), MOST_WORKSPACES);
    // What the ones that were not admitted say is not looked at: not their names, not their states,
    // not that the group has them.
    assert_eq!(setup.app.names.len(), MOST_WORKSPACES);
    assert_eq!(setup.app.statuses.len(), MOST_WORKSPACES);
    // They all left, and only the admitted ones are told so.
    assert_eq!(setup.app.left, MOST_WORKSPACES);
    assert!(setup.app.entered.is_empty());
    let told = setup.told();
    let destroyed = |wanted: fn(&Told) -> bool| told.iter().filter(|told| wanted(told)).count();
    assert_eq!(
        destroyed(|told| matches!(told, Told::WorkspaceDestroyed(_))),
        76
    );
    assert_eq!(destroyed(|told| matches!(told, Told::GroupDestroyed)), 6);
}

#[test]
fn dropping_the_manager_stops_it() {
    let mut setup = follow(two_workspaces());
    drop(setup.state.take());
    setup.roundtrip();
    assert!(setup.told().contains(&Told::Stopped));
}

#[test]
fn a_group_that_leaves_its_screen_is_told() {
    let setup = follow(Script {
        then_leave_output: true,
        ..two_workspaces()
    });
    // It came in and went out in the same step: the program is told both, in order.
    assert_eq!(setup.app.outputs, 0);
}

#[test]
fn a_workspace_that_leaves_its_group_is_no_longer_in_it() {
    let mut setup = follow(Script {
        then_remove: true,
        ..two_workspaces()
    });
    setup.roundtrip();
    // The first left (and was removed): only the second is in the group.
    assert_eq!(setup.app.entered.len(), 1);
    assert_eq!(
        setup.app.names[&setup.app.entered[0].1], "2",
        "the one that stays is the second"
    );
}
