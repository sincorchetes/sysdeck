// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

mod support;

use wayland_client::Proxy;
use wayland_protocols::xdg::shell::client::xdg_toplevel::State;

use super::*;
use crate::testing::output::{Command, Told, XdgAsked};
use support::{setup, states};

#[test]
fn a_window_is_made_with_what_it_asks_for_and_committed() {
    let mut setup = setup();
    let window = setup.window("login");
    window.set_title("Sign in");
    window.set_app_id("sysdeck-greeter");
    window.set_fullscreen(None);
    window.commit();
    setup.roundtrip();
    assert_eq!(
        setup.asked(),
        [
            XdgAsked::Made,
            XdgAsked::Title("Sign in".into()),
            XdgAsked::AppId("sysdeck-greeter".into()),
            XdgAsked::Fullscreen(false),
        ]
    );
    assert!(window.wl_surface().is_alive());
}

#[test]
fn a_name_that_is_too_long_is_cut_where_a_character_ends() {
    assert_eq!(cut("short"), "short");
    // Two bytes each: the limit falls between two characters, or in the middle of one (left out).
    assert_eq!(cut(&"é".repeat(MOST_TEXT)).len(), MOST_TEXT);
    assert_eq!(
        cut(&format!("a{}", "é".repeat(MOST_TEXT))).len(),
        MOST_TEXT - 1
    );
}

#[test]
fn a_configure_is_answered_first_and_told_once_for_the_pair_of_events() {
    let mut setup = setup();
    let _window = setup.window("login");
    setup.roundtrip();
    setup.asked();
    setup.control.send(Command::XdgConfigure(
        0,
        (1920, 1080),
        states(&[State::Fullscreen, State::Activated]),
    ));
    setup.control.send(Command::XdgConfigure(0, (0, 0), vec![]));
    setup.roundtrip();
    assert_eq!(
        setup.app.configured,
        [
            (
                "login",
                Configure {
                    size: (1920, 1080),
                    fullscreen: true,
                    activated: true
                }
            ),
            (
                "login",
                Configure {
                    size: (0, 0),
                    fullscreen: false,
                    activated: false
                }
            ),
        ]
    );
    assert_eq!(setup.asked(), [XdgAsked::Ack(1), XdgAsked::Ack(2)]);
}

#[test]
fn what_the_toplevel_said_waits_for_the_serial_that_completes_it() {
    let mut setup = setup();
    let _window = setup.window("login");
    setup.roundtrip();
    let said = states(&[State::Fullscreen]);
    setup.control.send(Command::XdgSays(0, (10, 10), said));
    setup.roundtrip();
    assert!(setup.app.configured.is_empty());
    setup.control.send(Command::XdgComplete(0));
    setup.roundtrip();
    let size_and_state = (
        setup.app.configured[0].1.size,
        setup.app.configured[0].1.fullscreen,
    );
    assert_eq!(size_and_state, ((10, 10), true));
}

#[test]
fn committing_a_window_commits_its_surface() {
    let mut setup = setup();
    let window = setup.window("login");
    setup.roundtrip();
    setup.told.try_iter().for_each(drop);
    window.commit();
    setup.roundtrip();
    assert!(setup.told.try_iter().any(|told| told == Told::Committed));
}

#[test]
fn a_size_that_is_not_a_screen_is_cut_and_a_negative_one_is_left_to_the_program() {
    let mut setup = setup();
    let _window = setup.window("login");
    setup.roundtrip();
    setup
        .control
        .send(Command::XdgConfigure(0, (i32::MAX, -5), vec![]));
    setup.roundtrip();
    assert_eq!(setup.app.configured[0].1.size, (MOST_SIZE, 0));
}

#[test]
fn states_that_are_not_known_or_too_many_are_left_out() {
    let mut setup = setup();
    let _window = setup.window("login");
    setup.roundtrip();
    let mut many = vec![9_999; 40];
    many.push(State::Fullscreen.into());
    setup.control.send(Command::XdgConfigure(0, (1, 1), many));
    setup.roundtrip();
    let told = setup.app.configured[0].1;
    // The fullscreen state came after the most that is read.
    assert!(!told.fullscreen && !told.activated);
}

#[test]
fn a_window_that_is_closed_is_told_once_and_nothing_more_of_it() {
    let mut setup = setup();
    let _window = setup.window("login");
    setup.roundtrip();
    setup.asked();
    setup.control.send(Command::XdgClose(0));
    setup.control.send(Command::XdgClose(0));
    // What a compositor must not do: more after it asked to close.
    setup.control.send(Command::XdgConfigure(0, (5, 5), vec![]));
    setup.roundtrip();
    assert_eq!(setup.app.closed, ["login"]);
    assert!(setup.app.configured.is_empty());
    assert!(setup.asked().is_empty(), "no answer after it closed");
}

#[test]
fn a_ping_is_answered_with_its_serial() {
    let mut setup = setup();
    setup.control.send(Command::XdgPing(77));
    setup.roundtrip();
    assert_eq!(setup.asked(), [XdgAsked::Pong(77)]);
}

#[test]
fn a_window_is_told_with_its_own_tag() {
    let mut setup = setup();
    let (_first, _second) = (setup.window("one"), setup.window("two"));
    setup.roundtrip();
    setup
        .control
        .send(Command::XdgConfigure(1, (10, 20), vec![]));
    setup.control.send(Command::XdgClose(0));
    setup.roundtrip();
    assert_eq!(setup.app.configured.len(), 1);
    assert_eq!(setup.app.configured[0].0, "two");
    assert_eq!(setup.app.closed, ["one"]);
}

#[test]
fn dropping_a_window_destroys_the_toplevel_then_its_surface_then_the_wl_surface() {
    let mut setup = setup();
    let window = setup.window("login");
    setup.roundtrip();
    setup.told.try_iter().for_each(drop);
    drop(window);
    setup.roundtrip();
    let told: Vec<_> = setup
        .told
        .try_iter()
        .filter(|told| {
            matches!(
                told,
                Told::Xdg(XdgAsked::ToplevelDestroyed | XdgAsked::SurfaceDestroyed)
                    | Told::SurfaceDestroyed
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            Told::Xdg(XdgAsked::ToplevelDestroyed),
            Told::Xdg(XdgAsked::SurfaceDestroyed),
            Told::SurfaceDestroyed
        ]
    );
}

#[test]
fn dropping_the_base_lets_it_go() {
    let mut setup = setup();
    drop(setup.shell.take());
    setup.roundtrip();
    assert!(setup.asked().contains(&XdgAsked::BaseDestroyed));
}
