// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::globals::registry_queue_init;
use wayland_client::{Connection, EventQueue, Proxy};

use super::*;
use crate::output::{Output, OutputHandler, OutputState};
use crate::registry::Globals;
use crate::testing::output::{Command, Control, Spec, Told, start_at};

/// A program that keeps what it is told.
struct App {
    outputs: OutputState,
    scales: Vec<(WlSurface, i32)>,
    frames: Vec<(WlSurface, u32)>,
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, surface: &WlSurface, factor: i32) {
        self.scales.push((surface.clone(), factor));
    }

    fn frame(&mut self, surface: &WlSurface, time: u32) {
        self.frames.push((surface.clone(), time));
    }
}

impl OutputHandler for App {
    fn new_output(&mut self, _: &Output) {}
}

impl Globals for App {
    fn global_added(
        &mut self,
        registry: &wayland_client::protocol::wl_registry::WlRegistry,
        name: u32,
        interface: &str,
        version: u32,
        queue: &QueueHandle<Self>,
    ) {
        self.outputs
            .added(registry, name, interface, version, queue);
    }

    fn global_removed(&mut self, name: u32, _: &QueueHandle<Self>) {
        self.outputs.removed(name);
    }
}

crate::delegate_registry!(App);
crate::delegate_output!(App);
crate::delegate_compositor!(App);

struct Setup {
    app: App,
    queue: EventQueue<App>,
    state: CompositorState,
    control: Control,
    told: Receiver<Told>,
}

impl Setup {
    fn roundtrip(&mut self) {
        for _ in 0..4 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    fn surface(&self) -> WlSurface {
        self.state.create_surface(&self.queue.handle())
    }
}

fn setup_at(screens: Vec<Spec>, version: u32) -> Setup {
    let (socket, control, told) = start_at(screens, version);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let state = CompositorState::bind(&globals, &handle).unwrap();
    let outputs = OutputState::new(&globals, &handle);
    let mut setup = Setup {
        app: App {
            outputs,
            scales: Vec::new(),
            frames: Vec::new(),
        },
        queue,
        state,
        control,
        told,
    };
    setup.roundtrip();
    setup
}

fn screen(name: &str, scale: i32) -> Spec {
    Spec {
        scale,
        ..Spec::named(name)
    }
}

#[test]
fn the_scale_that_the_compositor_prefers_is_told_once_for_each_change_and_for_its_own_surface() {
    let mut setup = setup_at(vec![screen("DP-1", 1)], 6);
    let (first, second) = (setup.surface(), setup.surface());
    setup.roundtrip();
    setup.control.send(Command::Prefer(0, 2));
    setup.control.send(Command::Prefer(0, 2));
    setup.control.send(Command::Prefer(1, 3));
    setup.control.send(Command::Prefer(0, 1));
    setup.roundtrip();
    assert_eq!(
        setup.app.scales,
        [(first.clone(), 2), (second, 3), (first, 1)]
    );
}

#[test]
fn once_the_compositor_says_what_suits_a_surface_the_screens_it_is_on_are_not_looked_at() {
    let mut setup = setup_at(vec![screen("DP-1", 4)], 6);
    let _surface = setup.surface();
    setup.roundtrip();
    setup.control.send(Command::Prefer(0, 2));
    setup.control.send(Command::Enter(0, 0));
    setup.roundtrip();
    assert_eq!(setup.app.scales.len(), 1);
    assert_eq!(setup.app.scales[0].1, 2);
}

#[test]
fn with_no_scale_preferred_the_biggest_of_the_screens_it_is_on_is_the_scale() {
    let mut setup = setup_at(vec![screen("a", 2), screen("b", 3)], 5);
    let surface = setup.surface();
    setup.roundtrip();
    setup.control.send(Command::Enter(0, 0));
    setup.control.send(Command::Enter(0, 1));
    setup.control.send(Command::Leave(0, 1));
    setup.control.send(Command::Leave(0, 0));
    setup.roundtrip();
    // 2 on the first, 3 when it is on both, 2 again when it left the second; nothing when it is on none.
    assert_eq!(
        setup.app.scales,
        [(surface.clone(), 2), (surface.clone(), 3), (surface, 2)]
    );
}

#[test]
fn a_surface_is_on_only_so_many_screens_that_count() {
    let screens = (1..=i32::try_from(MOST_ENTERED).unwrap() + 4)
        .map(|n| screen(&n.to_string(), n))
        .collect();
    let mut setup = setup_at(screens, 5);
    let _surface = setup.surface();
    setup.roundtrip();
    for output in 0..MOST_ENTERED + 4 {
        setup.control.send(Command::Enter(0, output));
    }
    setup.roundtrip();
    let last = setup.app.scales.last().map(|(_, scale)| *scale);
    assert_eq!(last, Some(i32::try_from(MOST_ENTERED).unwrap()));
}

#[test]
fn a_frame_that_was_asked_for_is_told_once_with_its_time() {
    let mut setup = setup_at(vec![screen("DP-1", 1)], 6);
    let surface = setup.surface();
    request_frame(&surface, &setup.queue.handle());
    setup.roundtrip();
    setup.control.send(Command::FrameDone(0, 1234));
    setup.control.send(Command::FrameDone(0, 5678));
    setup.roundtrip();
    assert_eq!(setup.app.frames, [(surface, 1234)]);
}

#[test]
fn a_region_is_given_its_rectangles_and_let_go_when_dropped() {
    let mut setup = setup_at(vec![screen("DP-1", 1)], 6);
    let region = setup.state.create_region(&setup.queue.handle());
    region.add(1, 2, 30, 40);
    assert!(region.as_proxy().is_alive());
    drop(region);
    setup.roundtrip();
    let told: Vec<_> = setup.told.try_iter().collect();
    assert_eq!(
        told,
        [Told::RegionAdded(1, 2, 30, 40), Told::RegionDestroyed]
    );
}

#[test]
fn a_screen_that_a_surface_leaves_after_the_compositor_said_its_scale_changes_nothing() {
    let mut setup = setup_at(vec![screen("a", 4), screen("b", 3)], 6);
    let surface = setup.surface();
    setup.roundtrip();
    setup.control.send(Command::Enter(0, 0));
    setup.control.send(Command::Prefer(0, 2));
    setup.control.send(Command::Leave(0, 1));
    setup.roundtrip();
    // 4 from the screen, then 2 from the compositor, and the screen that it left says nothing more.
    assert_eq!(setup.app.scales, [(surface.clone(), 4), (surface, 2)]);
}
