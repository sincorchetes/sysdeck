// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output::Transform;
use wayland_client::{Connection, EventQueue};

use super::*;
use crate::registry::Globals;
use crate::testing::output::{Command, Control, Spec, Told, start};

/// A program that keeps what it is told.
struct App {
    outputs: OutputState,
    new: Vec<Output>,
    updated: Vec<Output>,
    gone: Vec<Output>,
}

impl OutputHandler for App {
    fn new_output(&mut self, output: &Output) {
        self.new.push(output.clone());
    }

    fn update_output(&mut self, output: &Output) {
        self.updated.push(output.clone());
    }
}

impl Globals for App {
    fn global_added(
        &mut self,
        registry: &WlRegistry,
        name: u32,
        interface: &str,
        version: u32,
        queue: &QueueHandle<Self>,
    ) {
        self.outputs
            .added(registry, name, interface, version, queue);
    }

    fn global_removed(&mut self, name: u32, _: &QueueHandle<Self>) {
        self.gone.extend(self.outputs.removed(name));
    }
}

crate::delegate_registry!(App);
crate::delegate_output!(App);

struct Setup {
    app: App,
    queue: EventQueue<App>,
    control: Control,
    told: Receiver<Told>,
}

impl Setup {
    fn roundtrip(&mut self) {
        for _ in 0..4 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }
}

fn setup(screens: Vec<Spec>) -> Setup {
    let (socket, control, told) = start(screens);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let outputs = OutputState::new(&globals, &queue.handle());
    let mut setup = Setup {
        app: App {
            outputs,
            new: Vec::new(),
            updated: Vec::new(),
            gone: Vec::new(),
        },
        queue,
        control,
        told,
    };
    setup.roundtrip();
    setup
}

#[test]
fn a_screen_that_was_there_is_told_once_with_what_it_says_of_itself() {
    let mut spec = Spec::named("DP-1");
    spec.scale = 2;
    spec.position = (1920, -10);
    let setup = setup(vec![spec]);
    assert_eq!(setup.app.new.len(), 1);
    assert!(setup.app.updated.is_empty());
    let info = setup.app.new[0].info().unwrap();
    assert_eq!(info.name.as_deref(), Some("DP-1"));
    assert_eq!(info.description.as_deref(), Some("the screen DP-1"));
    assert_eq!((info.make.as_str(), info.model.as_str()), ("make", "model"));
    assert_eq!(info.scale, 2);
    assert_eq!(info.position, (1920, -10));
    assert_eq!(info.physical_size, (600, 340));
    assert_eq!(
        info.mode,
        Some(Mode {
            size: (1920, 1080),
            refresh: 60_000
        })
    );
    assert_eq!(info.transform, Transform::Normal);
}

#[test]
fn only_the_mode_it_is_in_is_kept() {
    let mut spec = Spec::named("DP-1");
    spec.modes = vec![
        (640, 480, 60_000, false),
        (2560, 1440, 144_000, true),
        (800, 600, 60_000, false),
    ];
    let setup = setup(vec![spec]);
    let mode = setup.app.new[0].info().unwrap().mode;
    assert_eq!(
        mode,
        Some(Mode {
            size: (2560, 1440),
            refresh: 144_000
        })
    );
}

#[test]
fn a_screen_that_is_plugged_in_later_is_told() {
    let mut setup = setup(vec![Spec::named("DP-1")]);
    setup.control.send(Command::Add(Spec::named("HDMI-A-1")));
    setup.roundtrip();
    let names: Vec<_> = setup
        .app
        .new
        .iter()
        .map(|output| output.info().unwrap().name.unwrap())
        .collect();
    assert_eq!(names, ["DP-1", "HDMI-A-1"]);
    assert_eq!(setup.app.outputs.outputs().count(), 2);
}

#[test]
fn a_screen_that_changes_is_told_as_an_update_and_not_as_a_new_one() {
    let mut setup = setup(vec![Spec::named("DP-1")]);
    setup.control.send(Command::Rescale(0, 3));
    setup.roundtrip();
    assert_eq!(setup.app.new.len(), 1);
    assert_eq!(setup.app.updated.len(), 1);
    assert_eq!(setup.app.updated[0].info().unwrap().scale, 3);
}

#[test]
fn a_screen_that_is_plugged_out_is_given_back_and_released() {
    let mut setup = setup(vec![Spec::named("DP-1"), Spec::named("DP-2")]);
    setup.control.send(Command::Remove(0));
    setup.roundtrip();
    assert_eq!(setup.app.gone.len(), 1);
    assert_eq!(
        setup.app.gone[0].info().unwrap().name.as_deref(),
        Some("DP-1")
    );
    assert_eq!(setup.app.outputs.outputs().count(), 1);
    let told: Vec<_> = setup.told.try_iter().collect();
    assert_eq!(told, [Told::Released("DP-1".into())]);
}

#[test]
fn what_a_screen_says_in_words_is_cut() {
    let mut spec = Spec::named("DP-1");
    spec.name = "ñ".repeat(300);
    spec.make = "m".repeat(300);
    let setup = setup(vec![spec]);
    let info = setup.app.new[0].info().unwrap();
    assert_eq!(info.name.unwrap(), "ñ".repeat(LONGEST_TEXT / 2));
    assert_eq!(info.make.len(), LONGEST_TEXT);
}

#[test]
fn no_more_screens_than_the_most_are_kept() {
    let screens = (0..MOST_OUTPUTS + 6)
        .map(|n| Spec::named(&n.to_string()))
        .collect();
    let setup = setup(screens);
    assert_eq!(setup.app.outputs.outputs().count(), MOST_OUTPUTS);
    assert_eq!(setup.app.new.len(), MOST_OUTPUTS);
}

#[test]
fn a_screen_of_a_version_without_done_is_not_bound_and_one_without_a_name_has_none() {
    // Version 2 is the first that is bound.
    let mut first = Spec::named("first");
    first.version = 2;
    assert_eq!(setup(vec![first]).app.new.len(), 1);
    let mut old = Spec::named("old");
    old.version = 1;
    let mut middle = Spec::named("middle");
    middle.version = 3;
    let setup = setup(vec![old, middle]);
    assert_eq!(setup.app.new.len(), 1);
    assert_eq!(setup.app.new[0].info().unwrap().name, None);
}

#[test]
fn what_is_not_a_screen_or_not_known_is_left_alone() {
    let mut setup = setup(vec![Spec::named("DP-1")]);
    assert!(setup.app.outputs.removed(9_999).is_none());
    assert_eq!(setup.app.outputs.outputs().count(), 1);
    setup.roundtrip();
}
