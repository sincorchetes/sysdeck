#![allow(clippy::unwrap_used)]

use std::ffi::OsStr;
use std::io;

use sysdeck_compositor::reexports::calloop::EventLoop;

use super::policy::{HEALTHY, REST};
use super::rest::session_display_commands;
use super::tests::{BASE, compositor, display_of_programs, files_of, offering};
use super::*;

fn displays(commands: Vec<(&'static str, Vec<OsString>)>) -> Vec<String> {
    commands
        .into_iter()
        .map(|(program, arguments)| {
            let arguments: Vec<_> = arguments.iter().map(|a| a.to_string_lossy()).collect();
            format!("{program} {}", arguments.join(" "))
        })
        .collect()
}

#[test]
fn a_display_is_set_for_the_bus_and_for_systemd_in_one_command() {
    assert_eq!(
        displays(session_display_commands(Some(OsStr::new(":7")))),
        ["dbus-update-activation-environment --systemd DISPLAY=:7"]
    );
}

#[test]
fn no_display_is_taken_away_from_the_bus_and_from_systemd() {
    assert_eq!(
        displays(session_display_commands(None)),
        [
            "dbus-update-activation-environment DISPLAY=",
            "systemctl --user unset-environment DISPLAY"
        ]
    );
}

#[test]
fn the_rest_is_longer_than_what_makes_a_run_healthy() {
    assert!(REST > HEALTHY);
}

#[test]
fn x_that_rests_has_no_display_no_files_and_something_that_will_offer_it_again() {
    let (events, mut state) = offering(BASE + 40);
    let token = state.rest_x_for(Duration::from_secs(60)).unwrap();
    assert_eq!(state.x_display, None);
    assert!(state.x_server.is_none());
    assert_eq!(files_of(BASE + 40), [false, false]);
    assert_eq!(display_of_programs(&state), Some(None));
    assert!(
        events.handle().update(&token).is_ok(),
        "nothing will offer it again"
    );
}

#[test]
fn x_that_is_not_offered_has_nothing_to_rest() {
    let events = EventLoop::try_new().unwrap();
    let mut state = compositor(&events);
    assert!(state.rest_x_for(Duration::from_secs(60)).is_none());
}

#[test]
fn after_the_rest_the_display_is_offered_again_with_the_stops_forgotten() {
    let (events, mut state) = offering(BASE + 41);
    let program = OsString::from("true");
    for _ in 0..GIVE_UP_AFTER {
        state.satellite_stopped(Duration::from_secs(2));
    }
    assert!(state.x_server.is_none(), "it does not rest");

    state.offer_after_rest(&events.handle(), &program, BASE + 42..=BASE + 42, |_| true);

    assert_eq!(state.x_display.as_deref(), Some(OsStr::new(":9142")));
    assert_eq!(state.x_server.as_ref().unwrap().quick_stops, 0);
    assert_eq!(files_of(BASE + 42), [true, true]);
    assert_eq!(files_of(BASE + 41), [false, false]);
}

#[test]
fn a_display_that_is_on_offer_is_not_offered_a_second_time() {
    let (events, mut state) = offering(BASE + 43);
    let program = OsString::from("true");

    state.offer_after_rest(&events.handle(), &program, BASE + 44..=BASE + 44, |_| true);

    assert_eq!(state.x_display.as_deref(), Some(OsStr::new(":9143")));
    assert_eq!(files_of(BASE + 44), [false, false]);
}

/// What `tell_session_display_with` would run: the program and its arguments, one per command.
fn told(state: &State) -> Vec<String> {
    let mut ran = Vec::new();
    state.tell_session_display_with(|command| {
        let arguments: Vec<_> = command.get_args().map(|a| a.to_string_lossy()).collect();
        ran.push(format!(
            "{} {}",
            command.get_program().to_string_lossy(),
            arguments.join(" ")
        ));
        Ok(())
    });
    ran
}

#[test]
fn on_the_bare_screen_the_session_is_told_the_display_that_is_on_offer() {
    let (_events, mut state) = offering(BASE + 45);
    state.bare = true;
    assert_eq!(
        told(&state),
        ["dbus-update-activation-environment --systemd DISPLAY=:9145"]
    );
}

#[test]
fn on_the_bare_screen_the_session_is_told_when_there_is_no_display() {
    let (_events, mut state) = offering(BASE + 46);
    state.bare = true;
    state.give_up_x();
    assert_eq!(
        told(&state),
        [
            "dbus-update-activation-environment DISPLAY=",
            "systemctl --user unset-environment DISPLAY"
        ]
    );
}

#[test]
fn nested_the_environment_is_the_hosts_and_the_session_is_told_nothing() {
    let (_events, mut state) = offering(BASE + 47);
    state.bare = false;
    assert!(told(&state).is_empty());
    state.give_up_x();
    assert!(told(&state).is_empty());
}

#[test]
fn a_command_that_cannot_be_run_does_not_stop_the_others() {
    let (_events, mut state) = offering(BASE + 48);
    state.bare = true;
    state.give_up_x();
    let mut tried = 0;
    state.tell_session_display_with(|_| {
        tried += 1;
        Err(io::Error::other("no such program"))
    });
    assert_eq!(tried, 2);
}
