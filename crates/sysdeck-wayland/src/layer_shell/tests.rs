// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::globals::registry_queue_init;
use wayland_client::{Connection, EventQueue, Proxy};

use super::*;
use crate::compositor::{CompositorHandler, CompositorState};
use crate::output::{Output, OutputHandler, OutputState};
use crate::registry::Globals;
use crate::testing::output::{Asked, Command, Control, Spec, Told, start};

/// A program that keeps what it is told.
struct App {
    outputs: OutputState,
    configured: Vec<(&'static str, Configure)>,
    closed: Vec<&'static str>,
}

impl LayerHandler for App {
    type Tag = &'static str;

    fn configure(&mut self, tag: &&'static str, configure: Configure) {
        self.configured.push((tag, configure));
    }

    fn closed(&mut self, tag: &&'static str) {
        self.closed.push(tag);
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &WlSurface, _: i32) {}
    fn frame(&mut self, _: &WlSurface, _: u32) {}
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
crate::delegate_layer_shell!(App, tag: &'static str);

struct Setup {
    app: App,
    queue: EventQueue<App>,
    compositor: CompositorState,
    shell: Option<LayerShellState>,
    control: Control,
    told: Receiver<Told>,
}

impl Setup {
    fn roundtrip(&mut self) {
        for _ in 0..4 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    fn layer(&self, tag: &'static str, output: Option<&WlOutput>) -> LayerSurface {
        let handle = self.queue.handle();
        let surface = self.compositor.create_surface(&handle);
        self.shell
            .as_ref()
            .unwrap()
            .create(surface, output, Layer::Top, "bar", tag, &handle)
    }

    /// What was asked of layers, and nothing else of what the compositor was told.
    fn asked(&self) -> Vec<Asked> {
        self.told
            .try_iter()
            .filter_map(|told| match told {
                Told::Layer(asked) => Some(asked),
                _ => None,
            })
            .collect()
    }
}

fn setup() -> Setup {
    let (socket, control, told) = start(vec![Spec::named("DP-1")]);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let compositor = CompositorState::bind(&globals, &handle).unwrap();
    let shell = LayerShellState::bind(&globals, &handle).unwrap();
    let outputs = OutputState::new(&globals, &handle);
    let mut setup = Setup {
        app: App {
            outputs,
            configured: Vec::new(),
            closed: Vec::new(),
        },
        queue,
        compositor,
        shell: Some(shell),
        control,
        told,
    };
    setup.roundtrip();
    setup
}

#[test]
fn a_layer_is_made_where_it_is_asked_with_what_it_asks_for_and_committed() {
    let mut setup = setup();
    let output = setup
        .app
        .outputs
        .outputs()
        .next()
        .unwrap()
        .as_proxy()
        .clone();
    let layer = setup.layer("bar", Some(&output));
    layer.set_size(0, 28);
    layer.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
    layer.set_margin(1, 2, 3, 4);
    layer.set_exclusive_zone(28);
    layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
    layer.set_layer(Layer::Overlay);
    layer.commit();
    setup.roundtrip();
    let top = Layer::Top;
    assert_eq!(
        setup.asked(),
        [
            Asked::Made {
                layer: top.into(),
                namespace: "bar".into(),
                output: true
            },
            Asked::Size(0, 28),
            Asked::Anchor((Anchor::Top | Anchor::Left | Anchor::Right).bits()),
            Asked::Margin(1, 2, 3, 4),
            Asked::Zone(28),
            Asked::Keyboard(KeyboardInteractivity::OnDemand.into()),
            Asked::Layer(Layer::Overlay.into()),
        ]
    );
    assert!(layer.wl_surface().is_alive());
}

#[test]
fn a_layer_with_no_screen_is_made_where_the_compositor_chooses() {
    let mut setup = setup();
    let _layer = setup.layer("tip", None);
    setup.roundtrip();
    let made = setup.asked().into_iter().next().unwrap();
    assert!(
        matches!(made, Asked::Made { output: false, .. }),
        "{made:?}"
    );
}

#[test]
fn what_the_compositor_says_of_the_size_is_answered_first_and_told_every_time() {
    let mut setup = setup();
    let layer = setup.layer("bar", None);
    layer.commit();
    setup.roundtrip();
    setup.asked();
    setup.control.send(Command::Configure(0, 1920, 28));
    setup.control.send(Command::Configure(0, 1280, 0));
    setup.roundtrip();
    let sizes: Vec<_> = setup.app.configured.iter().map(|(_, c)| c.size).collect();
    assert_eq!(sizes, [(1920, 28), (1280, 0)]);
    // Each serial was answered, in order, and nothing else was asked.
    assert_eq!(setup.asked(), [Asked::Ack(1), Asked::Ack(2)]);
}

#[test]
fn a_size_that_is_not_a_screen_is_cut() {
    let mut setup = setup();
    let _layer = setup.layer("bar", None);
    setup.roundtrip();
    setup
        .control
        .send(Command::Configure(0, u32::MAX, MOST_SIZE + 1));
    setup.roundtrip();
    assert_eq!(setup.app.configured[0].1.size, (MOST_SIZE, MOST_SIZE));
}

#[test]
fn a_layer_that_is_closed_is_told_once_and_nothing_more_of_it() {
    let mut setup = setup();
    let _layer = setup.layer("menu", None);
    setup.roundtrip();
    setup.asked();
    setup.control.send(Command::Close(0));
    setup.control.send(Command::Close(0));
    // What a compositor must not do: more after it closed the layer.
    setup.control.send(Command::Configure(0, 5, 5));
    setup.roundtrip();
    assert_eq!(setup.app.closed, ["menu"]);
    assert!(setup.app.configured.is_empty());
    assert!(
        setup.asked().is_empty(),
        "no answer to what came after it closed"
    );
}

#[test]
fn a_layer_is_told_with_its_own_tag() {
    let mut setup = setup();
    let (_first, _second) = (setup.layer("one", None), setup.layer("two", None));
    setup.roundtrip();
    setup.control.send(Command::Configure(1, 10, 20));
    setup.control.send(Command::Close(0));
    setup.roundtrip();
    assert_eq!(setup.app.configured.len(), 1);
    assert_eq!(setup.app.configured[0].0, "two");
    assert_eq!(setup.app.closed, ["one"]);
}

#[test]
fn dropping_a_layer_destroys_it_before_the_surface_it_was_made_on() {
    let mut setup = setup();
    let layer = setup.layer("bar", None);
    setup.roundtrip();
    setup.told.try_iter().for_each(drop);
    drop(layer);
    setup.roundtrip();
    let told: Vec<_> = setup
        .told
        .try_iter()
        .filter(|told| matches!(told, Told::Layer(Asked::Destroyed) | Told::SurfaceDestroyed))
        .collect();
    assert_eq!(
        told,
        [Told::Layer(Asked::Destroyed), Told::SurfaceDestroyed]
    );
}

#[test]
fn the_input_region_and_the_commit_go_to_the_surface() {
    let mut setup = setup();
    let layer = setup.layer("tip", None);
    let region = setup.compositor.create_region(&setup.queue.handle());
    layer.set_input_region(Some(&region));
    layer.set_input_region(None);
    layer.commit();
    setup.roundtrip();
    let told: Vec<_> = setup
        .told
        .try_iter()
        .filter(|told| matches!(told, Told::InputRegion(_) | Told::Committed))
        .collect();
    assert_eq!(
        told,
        [
            Told::InputRegion(true),
            Told::InputRegion(false),
            Told::Committed
        ]
    );
}

#[test]
fn dropping_the_shell_lets_it_go() {
    let mut setup = setup();
    drop(setup.shell.take());
    setup.roundtrip();
    let told: Vec<_> = setup.told.try_iter().collect();
    assert!(told.contains(&Told::LayerShellDestroyed), "{told:?}");
}
