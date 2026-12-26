// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::EventQueue;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_seat::WlSeat};

use super::*;
use crate::testing::idle_notify::{Script, Told, start};

/// A program that keeps what it is told, in order.
#[derive(Default)]
struct App {
    heard: Vec<(&'static str, &'static str)>,
}

impl IdleNotifyHandler for App {
    type Tag = &'static str;

    fn idled(&mut self, tag: &&'static str) {
        self.heard.push((tag, "idled"));
    }

    fn resumed(&mut self, tag: &&'static str) {
        self.heard.push((tag, "resumed"));
    }
}

crate::delegate_idle_notify!(App, tag: &'static str);
wayland_client::delegate_noop!(App: ignore WlSeat);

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
    notifier: Option<IdleNotifierState>,
    seat: WlSeat,
    told: Receiver<Told>,
}

fn setup(script: Script) -> Setup {
    let (socket, told) = start(script);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).unwrap();
    let notifier = IdleNotifierState::bind(&globals, &handle).unwrap();
    Setup {
        app: App::default(),
        queue,
        notifier: Some(notifier),
        seat,
        told,
    }
}

impl Setup {
    fn notify(&self, seconds: u64, tag: &'static str) -> Notification {
        let handle = self.queue.handle();
        self.notifier.as_ref().unwrap().notify(
            &self.seat,
            Duration::from_secs(seconds),
            tag,
            &handle,
        )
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
fn a_wait_is_asked_for_in_milliseconds_and_idle_and_back_are_told_in_order() {
    let mut setup = setup(Script {
        idled: 1,
        resumed: 1,
    });
    let _wait = setup.notify(300, "lock");
    setup.roundtrip();
    assert_eq!(setup.app.heard, [("lock", "idled"), ("lock", "resumed")]);
    assert_eq!(setup.told(), [Told::Asked(300_000)]);
}

#[test]
fn what_the_compositor_repeats_is_told_once() {
    let mut setup = setup(Script {
        idled: 3,
        resumed: 3,
    });
    let _wait = setup.notify(60, "dim");
    setup.roundtrip();
    assert_eq!(setup.app.heard, [("dim", "idled"), ("dim", "resumed")]);
}

#[test]
fn being_back_is_not_told_if_idle_never_was() {
    let mut setup = setup(Script {
        idled: 0,
        resumed: 2,
    });
    let _wait = setup.notify(60, "dim");
    setup.roundtrip();
    assert!(setup.app.heard.is_empty());
}

#[test]
fn a_time_that_does_not_fit_is_cut_to_what_does() {
    let mut setup = setup(Script::default());
    let _wait = setup.notify(u64::MAX / 1000, "never");
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::Asked(u32::MAX)]);
}

#[test]
fn each_wait_is_told_with_its_own_tag() {
    let mut setup = setup(Script {
        idled: 1,
        resumed: 0,
    });
    let (first, second) = (setup.notify(60, "dim"), setup.notify(300, "lock"));
    setup.roundtrip();
    let mut heard = setup.app.heard.clone();
    heard.sort_unstable();
    assert_eq!(heard, [("dim", "idled"), ("lock", "idled")]);
    drop((first, second));
}

#[test]
fn dropping_a_wait_takes_it_back() {
    let mut setup = setup(Script::default());
    drop(setup.notify(60, "dim"));
    setup.roundtrip();
    let told = setup.told();
    assert!(told.contains(&Told::Destroyed), "{told:?}");
}

#[test]
fn dropping_the_notifier_tells_the_compositor() {
    let mut setup = setup(Script::default());
    drop(setup.notifier.take());
    setup.roundtrip();
    assert!(setup.told().contains(&Told::NotifierDestroyed));
}
