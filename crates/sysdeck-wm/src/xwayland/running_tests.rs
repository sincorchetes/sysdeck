//! The satellite as it runs: started with the sockets, waited for, and listened for again.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use sysdeck_compositor::reexports::calloop::EventLoop;

use super::tests::{BASE, compositor};
use super::*;

/// A folder of a test, taken away when it ends, with a program that writes the arguments it was given.
struct Fake {
    folder: PathBuf,
    program: PathBuf,
    arguments: PathBuf,
}

impl Fake {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("sysdeck-xw-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (program, arguments) = (folder.join("satellite"), folder.join("arguments"));
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$DISPLAY\" \"$@\" > '{}.tmp'\nmv '{}.tmp' '{}'\n",
            arguments.display(),
            arguments.display(),
            arguments.display()
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            folder,
            program,
            arguments,
        }
    }

    /// What the program was started with, one argument for each line, once it has written it.
    fn started_with(&self) -> Vec<String> {
        let waited = Instant::now();
        while !self.arguments.exists() {
            assert!(
                waited.elapsed() < Duration::from_secs(10),
                "it never started"
            );
            thread::sleep(Duration::from_millis(10));
        }
        fs::read_to_string(&self.arguments)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// A compositor that offers one display with the program of `fake`.
fn offering_with(fake: &Fake, number: u32) -> (EventLoop<'static, App>, State) {
    let events = EventLoop::try_new().unwrap();
    let mut state = compositor(&events);
    state.offer_display(
        &events.handle(),
        &fake.program.clone().into_os_string(),
        number..=number,
        is_free, // sweeps what a test that was killed left
    );
    assert!(state.x_server.is_some());
    (events, state)
}

#[test]
fn the_satellite_is_started_with_the_display_and_the_two_sockets_when_a_program_connects() {
    let fake = Fake::new("start");
    let (_events, mut state) = offering_with(&fake, BASE + 20);
    state.satellite_wanted(0);
    // Its environment says the display too (the first line), then it is told the display and each of
    // the two sockets that it is lent: the number of a file descriptor each, and not the same.
    let arguments = fake.started_with();
    let [environment, display, first_flag, first, second_flag, second] = arguments.as_slice()
    else {
        panic!("not what the satellite is started with: {arguments:?}");
    };
    assert_eq!((environment.as_str(), display.as_str()), (":9120", ":9120"));
    assert_eq!(
        (first_flag.as_str(), second_flag.as_str()),
        ("-listenfd", "-listenfd")
    );
    assert!(first.parse::<u32>().is_ok() && second.parse::<u32>().is_ok());
    assert_ne!(first, second);
}

#[test]
fn nothing_is_started_when_x_is_not_on_offer() {
    let events = EventLoop::<App>::try_new().unwrap();
    let mut state = compositor(&events);
    state.satellite_wanted(0);
    state.listen_again();
    assert_eq!(state.x_display, None);
}

#[test]
fn the_other_socket_is_not_watched_while_the_satellite_runs_and_is_again_when_it_stops() {
    let fake = Fake::new("watch");
    let (events, mut state) = offering_with(&fake, BASE + 21);
    let handle = events.handle();
    let watchers = state.x_server.as_ref().unwrap().watchers.clone();
    // `enable` only works on a source that is not on: it tells which one is.
    assert!(handle.enable(&watchers[0]).is_err());
    assert!(handle.enable(&watchers[1]).is_err());
    state.satellite_wanted(0);
    fake.started_with();
    assert!(
        handle.enable(&watchers[1]).is_ok(),
        "the other socket stayed watched"
    );
    assert!(
        handle.enable(&watchers[0]).is_err(),
        "the socket that was asked is the one left alone"
    );
    handle.disable(&watchers[0]).unwrap();
    handle.disable(&watchers[1]).unwrap();
    state.listen_again();
    assert!(
        handle.enable(&watchers[0]).is_err(),
        "it was not offered again"
    );
    assert!(
        handle.enable(&watchers[1]).is_err(),
        "it was not offered again"
    );
}

#[test]
fn a_program_that_cannot_be_started_counts_as_a_stop_of_no_time() {
    let events = EventLoop::try_new().unwrap();
    let mut state = compositor(&events);
    let missing = OsString::from("/nonexistent/satellite");
    state.offer_display(&events.handle(), &missing, BASE + 22..=BASE + 22, |_| true);
    for _ in 0..GIVE_UP_AFTER {
        assert!(state.x_server.is_some());
        state.satellite_wanted(0);
    }
    assert!(
        state.x_server.is_none(),
        "it went on offering what cannot start"
    );
    assert_eq!(state.x_display, None);
}

#[test]
fn how_long_the_satellite_ran_is_told_when_it_stops() {
    let mut events: EventLoop<'static, Vec<Duration>> = EventLoop::try_new().unwrap();
    let (sender, receiver) = channel::channel::<Duration>();
    events
        .handle()
        .insert_source(receiver, |event, (), told| {
            if let Event::Msg(ran) = event {
                told.push(ran);
            }
        })
        .unwrap();
    let child = Command::new("sleep").arg("0.2").spawn().unwrap();
    wait_for(child, &sender);
    let mut told = Vec::new();
    events
        .dispatch(Duration::from_millis(500), &mut told)
        .unwrap();
    assert_eq!(told.len(), 1);
    assert!(told[0] >= Duration::from_millis(150), "{:?}", told[0]);
    assert!(told[0] < Duration::from_secs(10), "{:?}", told[0]);
}
