// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::EventQueue;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::protocol::{
    wl_compositor::WlCompositor, wl_registry::WlRegistry, wl_seat::WlSeat,
};

use super::*;
use crate::testing::activation::{Answer, Asked, Told, start};

type Heard = Vec<(&'static str, Option<String>)>;

/// A program that keeps what it is told, in order.
#[derive(Default)]
struct App {
    heard: Heard,
}

impl ActivationHandler for App {
    type Tag = &'static str;

    fn token(&mut self, tag: &&'static str, token: Option<String>) {
        self.heard.push((tag, token));
    }
}

crate::delegate_activation!(App, tag: &'static str);
wayland_client::delegate_noop!(App: ignore WlSeat);
wayland_client::delegate_noop!(App: ignore WlCompositor);
wayland_client::delegate_noop!(App: ignore WlSurface);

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
    activation: Option<ActivationState>,
    seat: WlSeat,
    surface: WlSurface,
    told: Receiver<Told>,
}

fn setup(answer: Answer) -> Setup {
    let (socket, told) = start(answer);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).unwrap();
    let compositor: WlCompositor = globals.bind(&handle, 1..=1, ()).unwrap();
    let surface = compositor.create_surface(&handle, ());
    let activation = ActivationState::bind(&globals, &handle).unwrap();
    Setup {
        app: App::default(),
        queue,
        activation: Some(activation),
        seat,
        surface,
        told,
    }
}

impl Setup {
    fn state(&self) -> &ActivationState {
        self.activation.as_ref().unwrap()
    }

    fn ask(&self, request: Request, tag: &'static str) -> Result<(), Refused> {
        self.state()
            .request_token(request, tag, &self.queue.handle())
    }

    fn roundtrip(&mut self) {
        for _ in 0..3 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    fn told(&self) -> Vec<Told> {
        self.told.try_iter().collect()
    }
}

#[test]
fn a_token_is_asked_with_what_is_known_and_the_program_gets_it_once() {
    let mut setup = setup(Answer::Token("abc123".into()));
    let request = Request {
        app_id: Some("org.example.App".into()),
        seat_and_serial: Some((setup.seat.clone(), 77)),
        surface: Some(setup.surface.clone()),
    };
    setup.ask(request, "click").unwrap();
    setup.roundtrip();
    assert_eq!(setup.app.heard, [("click", Some("abc123".into()))]);
    let asked = Asked {
        serial: Some(77),
        app_id: Some("org.example.App".into()),
        surface: true,
    };
    assert_eq!(setup.told(), [Told::Asked(asked), Told::TokenDestroyed]);
}

#[test]
fn a_request_with_nothing_is_asked_with_nothing() {
    let mut setup = setup(Answer::Token("t".into()));
    setup.ask(Request::default(), "bare").unwrap();
    setup.roundtrip();
    assert_eq!(setup.told()[0], Told::Asked(Asked::default()));
}

#[test]
fn what_the_compositor_repeats_is_told_once() {
    let mut setup = setup(Answer::Twice("abc".into()));
    setup.ask(Request::default(), "click").unwrap();
    setup.roundtrip();
    assert_eq!(setup.app.heard.len(), 1);
}

#[test]
fn a_token_that_is_empty_or_too_long_is_told_as_none() {
    for text in [String::new(), "x".repeat(MOST_TOKEN + 1)] {
        let mut setup = setup(Answer::Token(text));
        setup.ask(Request::default(), "click").unwrap();
        setup.roundtrip();
        assert_eq!(setup.app.heard, [("click", None)]);
    }
    let mut setup = setup(Answer::Token("x".repeat(MOST_TOKEN)));
    setup.ask(Request::default(), "click").unwrap();
    setup.roundtrip();
    assert_eq!(
        setup.app.heard[0].1.as_ref().map(String::len),
        Some(MOST_TOKEN)
    );
}

#[test]
fn the_name_of_the_program_is_cut_and_one_with_a_zero_is_refused() {
    let mut setup = setup(Answer::Silent);
    let long = Request {
        app_id: Some("a".repeat(MOST_APP_ID + 50)),
        ..Request::default()
    };
    setup.ask(long, "long").unwrap();
    let zero = Request {
        app_id: Some("a\0b".into()),
        ..Request::default()
    };
    assert_eq!(setup.ask(zero, "zero"), Err(Refused::Zero));
    setup.roundtrip();
    let told = setup.told();
    let [Told::Asked(asked)] = told.as_slice() else {
        panic!("{told:?}");
    };
    assert_eq!(asked.app_id.as_ref().map(String::len), Some(MOST_APP_ID));
}

#[test]
fn only_so_many_requests_wait_and_an_answer_gives_the_place_back() {
    let setup = setup(Answer::Silent);
    for _ in 0..MOST_PENDING {
        setup.ask(Request::default(), "wait").unwrap();
    }
    assert_eq!(setup.ask(Request::default(), "more"), Err(Refused::TooMany));
    let mut answering = self::setup(Answer::Token("t".into()));
    for _ in 0..MOST_PENDING {
        answering.ask(Request::default(), "wait").unwrap();
    }
    answering.roundtrip();
    assert!(answering.ask(Request::default(), "again").is_ok());
}

#[test]
fn a_surface_is_activated_with_the_token_it_was_given() {
    let mut setup = setup(Answer::Silent);
    setup
        .state()
        .activate("from-another", &setup.surface)
        .unwrap();
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::Activated("from-another".into())]);
}

#[test]
fn a_token_that_cannot_be_sent_is_refused_and_nothing_goes_out() {
    let mut setup = setup(Answer::Silent);
    let surface = setup.surface.clone();
    assert_eq!(setup.state().activate("", &surface), Err(Refused::Token));
    let long = "x".repeat(MOST_TOKEN + 1);
    assert_eq!(setup.state().activate(&long, &surface), Err(Refused::Token));
    assert_eq!(setup.state().activate("a\0b", &surface), Err(Refused::Zero));
    let most = "x".repeat(MOST_TOKEN);
    assert_eq!(setup.state().activate(&most, &surface), Ok(()));
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::Activated(most)]);
}

#[test]
fn dropping_the_manager_tells_the_compositor() {
    let mut setup = setup(Answer::Silent);
    drop(setup.activation.take());
    setup.roundtrip();
    assert!(setup.told().contains(&Told::ManagerDestroyed));
}
