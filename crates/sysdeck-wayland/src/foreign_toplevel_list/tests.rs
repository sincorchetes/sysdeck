// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::collections::HashMap;
use std::sync::mpsc::Receiver;

use wayland_client::EventQueue;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;

use super::*;
use crate::testing::foreign_toplevel_list::{Script, Spec, Told, start};

/// A program that keeps what it is told.
#[derive(Default)]
struct App {
    toplevels: Vec<Toplevel>,
    identifiers: HashMap<Toplevel, String>,
    titles: HashMap<Toplevel, String>,
    app_ids: HashMap<Toplevel, String>,
    done: usize,
    closed: usize,
    finished: bool,
}

impl ForeignToplevelHandler for App {
    fn toplevel_added(&mut self, toplevel: &Toplevel) {
        self.toplevels.push(toplevel.clone());
    }
    fn title(&mut self, toplevel: &Toplevel, title: String) {
        self.titles.insert(toplevel.clone(), title);
    }
    fn app_id(&mut self, toplevel: &Toplevel, app_id: String) {
        self.app_ids.insert(toplevel.clone(), app_id);
    }
    fn identifier(&mut self, toplevel: &Toplevel, identifier: String) {
        self.identifiers.insert(toplevel.clone(), identifier);
    }
    fn done(&mut self, _: &Toplevel) {
        self.done += 1;
    }
    fn closed(&mut self, _: &Toplevel) {
        self.closed += 1;
    }
    fn finished(&mut self) {
        self.finished = true;
    }
}

crate::delegate_foreign_toplevel_list!(App);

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
    state: Option<ForeignToplevelListState>,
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

fn follow(script: Script) -> Setup {
    let (socket, told) = start(script);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, mut queue) = registry_queue_init::<App>(&connection).unwrap();
    let state = ForeignToplevelListState::bind(&globals, &queue.handle()).unwrap();
    let mut app = App::default();
    for _ in 0..3 {
        queue.roundtrip(&mut app).unwrap();
    }
    Setup {
        app,
        queue,
        state: Some(state),
        told,
    }
}

fn spec(identifier: &str, title: &str, app_id: &str) -> Spec {
    Spec {
        identifier: identifier.to_owned(),
        title: title.to_owned(),
        app_id: app_id.to_owned(),
    }
}

#[test]
fn each_window_comes_with_what_it_says_of_itself() {
    let setup = follow(Script {
        toplevels: vec![spec("a1", "Terminal", "foot"), spec("b2", "Files", "files")],
        ..Script::default()
    });
    let app = &setup.app;
    assert_eq!(app.toplevels.len(), 2);
    let first = &app.toplevels[0];
    assert_eq!(app.identifiers[first], "a1");
    assert_eq!(app.titles[first], "Terminal");
    assert_eq!(app.app_ids[first], "foot");
    let second = &app.toplevels[1];
    assert_eq!(app.identifiers[second], "b2");
    assert_eq!(app.titles[second], "Files");
    assert_eq!(app.done, 2);
    assert!(first.as_proxy().is_alive());
    assert_ne!(first, second);
}

#[test]
fn what_a_window_says_is_cut_at_a_letter() {
    let long = "ñ".repeat(LONGEST_TEXT);
    let setup = follow(Script {
        toplevels: vec![spec(&long, &long, &long)],
        ..Script::default()
    });
    let window = &setup.app.toplevels[0];
    let expected = "ñ".repeat(LONGEST_TEXT / 2);
    assert_eq!(setup.app.titles[window], expected);
    assert_eq!(setup.app.app_ids[window], expected);
    assert_eq!(setup.app.identifiers[window], expected);
}

#[test]
fn a_window_that_closes_is_told_and_its_handle_is_destroyed() {
    let mut setup = follow(Script {
        toplevels: vec![spec("a1", "t", "x"), spec("b2", "t", "x")],
        then_close_first: true,
    });
    setup.roundtrip();
    assert_eq!(setup.app.closed, 1);
    let told = setup.told();
    assert!(
        told.contains(&Told::HandleDestroyed("a1".into())),
        "{told:?}"
    );
    assert!(
        !told.contains(&Told::HandleDestroyed("b2".into())),
        "{told:?}"
    );
}

#[test]
fn the_windows_beyond_the_limit_are_destroyed_and_never_told() {
    let toplevels = (0..MOST_TOPLEVELS + 10)
        .map(|n| spec(&n.to_string(), "t", "x"))
        .collect();
    let mut setup = follow(Script {
        toplevels,
        ..Script::default()
    });
    setup.roundtrip();
    assert_eq!(setup.app.toplevels.len(), MOST_TOPLEVELS);
    // What the others say is not looked at either.
    assert_eq!(setup.app.titles.len(), MOST_TOPLEVELS);
    assert_eq!(setup.app.done, MOST_TOPLEVELS);
    let destroyed = setup
        .told()
        .iter()
        .filter(|told| matches!(told, Told::HandleDestroyed(_)))
        .count();
    assert_eq!(destroyed, 10);
}

#[test]
fn letting_the_list_go_stops_it_and_the_end_is_told() {
    let mut setup = follow(Script::default());
    drop(setup.state.take());
    setup.roundtrip();
    assert!(setup.told().contains(&Told::Stopped));
    assert!(setup.app.finished);
}
