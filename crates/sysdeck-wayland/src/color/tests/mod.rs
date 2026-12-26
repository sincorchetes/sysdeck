// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_compositor::WlCompositor, wl_output::WlOutput, wl_registry::WlRegistry,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::{
    Primaries as SeenPrimaries, RenderIntent as SeenIntent, TransferFunction as SeenCurve,
};

use super::*;

mod fake;
mod world;
use fake::Seen;

/// A program that keeps what it is told.
#[derive(Default)]
struct App {
    supported: Option<Supported>,
    described: Vec<(&'static str, Subject, Description)>,
    failed: Vec<(&'static str, Failure)>,
}

impl ColorHandler for App {
    type Tag = &'static str;

    fn supported(&mut self, supported: Supported) {
        self.supported = Some(supported);
    }

    fn described(&mut self, tag: &&'static str, subject: Subject, description: Description) {
        self.described.push((tag, subject, description));
    }

    fn failed(&mut self, tag: &&'static str, _: Subject, failure: Failure) {
        self.failed.push((tag, failure));
    }
}

crate::delegate_color!(App, tag: &'static str);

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
wayland_client::delegate_noop!(App: ignore WlCompositor);
wayland_client::delegate_noop!(App: ignore WlSurface);
wayland_client::delegate_noop!(App: ignore WlOutput);

struct Setup {
    app: App,
    queue: EventQueue<App>,
    color: ColorState,
    surface: WlSurface,
    output: WlOutput,
    seen: Receiver<Seen>,
}

impl Setup {
    /// Round trips until `done` says so, at most a few: the answers come in steps.
    fn settle(&mut self, done: impl Fn(&App) -> bool) {
        for _ in 0..20 {
            if done(&self.app) {
                return;
            }
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }
}

/// A connection to the compositor of the test, with the manager bound and nothing asked yet.
fn setup() -> Setup {
    let (socket, seen) = world::start();
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, mut queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let color = ColorState::bind(&globals, &handle).unwrap();
    let compositor: WlCompositor = globals.bind(&handle, 1..=6, ()).unwrap();
    let output: WlOutput = globals.bind(&handle, 1..=4, ()).unwrap();
    let surface = compositor.create_surface(&handle, ());
    let mut app = App::default();
    // What is bound is not known until the compositor has said it.
    queue.roundtrip(&mut app).unwrap();
    Setup {
        app,
        queue,
        color,
        surface,
        output,
        seen,
    }
}

#[test]
fn what_the_compositor_supports_is_told_once_and_without_repeats() {
    let setup = setup();
    let supported = setup.app.supported.clone().unwrap();
    assert_eq!(setup.color.supported(), Some(supported.clone()));
    assert!(supported.parametric && supported.perceptual);
    // The compositor said sRGB twice.
    assert_eq!(supported.primaries, [Primaries::Srgb, Primaries::Bt2020]);
    assert_eq!(
        supported.transfers,
        [TransferFunction::Gamma22, TransferFunction::St2084Pq]
    );
}

#[test]
fn a_description_of_named_values_is_set_on_the_surface_with_the_perceptual_intent() {
    let mut setup = setup();
    let handle = setup.queue.handle();
    let surface = setup.color.surface(&setup.surface, &handle);
    surface
        .set(
            (Primaries::Srgb, TransferFunction::Gamma22),
            "window",
            &handle,
        )
        .unwrap();
    setup.queue.roundtrip(&mut setup.app).unwrap();
    setup.queue.roundtrip(&mut setup.app).unwrap();
    let seen = setup
        .seen
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert_eq!(
        seen,
        Seen::Set(
            SeenPrimaries::Srgb,
            SeenCurve::Gamma22,
            SeenIntent::Perceptual
        )
    );
    assert!(setup.app.failed.is_empty());
}

#[test]
fn values_the_compositor_did_not_announce_are_refused_before_anything_is_sent() {
    let mut setup = setup();
    let handle = setup.queue.handle();
    let surface = setup.color.surface(&setup.surface, &handle);
    let wide = (Primaries::DisplayP3, TransferFunction::Gamma22);
    assert_eq!(
        surface.set(wide, "window", &handle),
        Err(Refused::Unsupported)
    );
    setup.queue.roundtrip(&mut setup.app).unwrap();
    assert!(setup.seen.try_recv().is_err());
}

#[test]
fn a_description_that_the_compositor_fails_to_make_is_told_as_a_failure() {
    let mut setup = setup();
    let handle = setup.queue.handle();
    let surface = setup.color.surface(&setup.surface, &handle);
    // Announced, and then refused when it is made: the compositor of the test cannot make HDR.
    surface
        .set(
            (Primaries::Bt2020, TransferFunction::St2084Pq),
            "hdr",
            &handle,
        )
        .unwrap();
    setup.settle(|app| !app.failed.is_empty());
    assert_eq!(setup.app.failed, [("hdr", Failure::Unsupported)]);
    assert!(setup.seen.try_recv().is_err());
}

#[test]
fn what_the_compositor_prefers_for_a_surface_is_read_with_its_luminance() {
    let mut setup = setup();
    let handle = setup.queue.handle();
    let _following = setup
        .color
        .follow_surface(&setup.surface, "window", &handle);
    setup.settle(|app| !app.described.is_empty());
    let expected = Description {
        primaries: Some(Primaries::Bt2020),
        transfer: Some(TransferFunction::St2084Pq),
        luminance: Some(Luminance {
            min: 50,
            max: 1000,
            reference: 203,
        }),
    };
    assert_eq!(
        setup.app.described,
        [("window", Subject::Preferred, expected)]
    );
}

#[test]
fn what_an_output_shows_is_read_as_soon_as_it_is_followed() {
    let mut setup = setup();
    let handle = setup.queue.handle();
    let _following = setup.color.follow_output(&setup.output, "screen", &handle);
    // The compositor of the test says that the screen changed once, right after the first answer:
    // it is told again.
    setup.settle(|app| app.described.len() >= 2);
    assert_eq!(setup.app.described.len(), 2);
    for (tag, subject, description) in &setup.app.described {
        assert_eq!((*tag, *subject), ("screen", Subject::Output));
        assert_eq!(description.primaries, Some(Primaries::Srgb));
        assert_eq!(description.transfer, Some(TransferFunction::Gamma22));
    }
}

#[test]
fn dropping_what_follows_a_surface_or_an_output_tells_the_compositor() {
    let mut setup = setup();
    let handle = setup.queue.handle();
    drop(
        setup
            .color
            .follow_surface(&setup.surface, "window", &handle),
    );
    drop(setup.color.follow_output(&setup.output, "screen", &handle));
    setup.queue.roundtrip(&mut setup.app).unwrap();
    let seen: Vec<_> = setup.seen.try_iter().collect();
    assert!(seen.contains(&Seen::FeedbackDestroyed), "{seen:?}");
    assert!(seen.contains(&Seen::OutputDestroyed), "{seen:?}");
}

#[test]
fn taking_the_description_off_and_dropping_the_handle_are_told_to_the_compositor() {
    let mut setup = setup();
    let handle = setup.queue.handle();
    let surface = setup.color.surface(&setup.surface, &handle);
    surface.unset();
    drop(surface);
    setup.queue.roundtrip(&mut setup.app).unwrap();
    assert_eq!(
        setup
            .seen
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap(),
        Seen::Unset
    );
    assert_eq!(
        setup
            .seen
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap(),
        Seen::SurfaceObjectDestroyed
    );
}

mod places;
