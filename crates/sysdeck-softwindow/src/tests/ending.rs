//! How it ends: the program does, the compositor closes the window, or something fails.

use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

use sysdeck_wayland::reexports::wayland_client::Connection;
use sysdeck_wayland::testing::output::{Command, Spec, start};

use crate::app::Client;
use crate::fakes::{Fails, Fake, Shared};
use crate::mode::Mode;
use sysdeck_terminal::host::Spawner;

/// Runs a window to the end, in a thread that it cannot hold for more than ten seconds: `then` says
/// what the compositor does once the window is made, and `ends_with` is what `run` gave.
fn ran(
    spawner: impl Fn(&Arc<Fake>) -> Box<dyn Spawner> + Send + 'static,
    then: impl Fn(
        &sysdeck_wayland::testing::output::Control,
        &mut Option<std::sync::mpsc::Sender<Vec<u8>>>,
    ) + Send
    + 'static,
) -> Result<(), String> {
    let (done, result) = channel();
    std::thread::spawn(move || {
        let (socket, control, _told) = start(vec![Spec::named("DP-1")]);
        let connection = Connection::from_socket(socket).unwrap();
        let (fake, program, _) = Fake::new();
        let client = Client::new(connection, spawner(&fake), Mode::Greeter).unwrap();
        // The window is made on the compositor once the loop has turned.
        let mut client = client;
        for _ in 0..10 {
            client.step(Duration::from_millis(10)).unwrap();
        }
        control.send(Command::XdgConfigure(0, (640, 480), Vec::new()));
        let mut program = Some(program);
        then(&control, &mut program);
        let _ = done.send(client.run());
        drop(program);
    });
    result
        .recv_timeout(Duration::from_secs(10))
        .expect("it ended")
}

#[test]
fn it_ends_well_when_the_program_does() {
    let ended = ran(
        |fake| Box::new(Shared(Arc::clone(fake))),
        |_, program| drop(program.take()),
    );
    assert_eq!(ended, Ok(()));
}

#[test]
fn it_ends_well_when_the_compositor_closes_the_window() {
    let ended = ran(
        |fake| Box::new(Shared(Arc::clone(fake))),
        |control, _| control.send(Command::XdgClose(0)),
    );
    assert_eq!(ended, Ok(()));
}

#[test]
fn a_program_that_cannot_start_ends_it_and_says_which() {
    let ended = ran(|_| Box::new(Fails), |_, _| {});
    let reason = ended.unwrap_err();
    assert!(
        reason.contains("could not start sysdeck-greeter"),
        "{reason}"
    );
    assert!(reason.contains("no such program"), "{reason}");
}

#[test]
fn a_window_that_is_too_big_is_refused_and_ends_it() {
    let ended = ran(
        |fake| Box::new(Shared(Arc::clone(fake))),
        |control, _| {
            // 16384 by 16384 pixels of four bytes are 1 GiB: more than a buffer may have.
            control.send(Command::XdgConfigure(0, (16_384, 16_384), Vec::new()));
        },
    );
    let reason = ended.unwrap_err();
    assert!(reason.contains("16384x16384"), "{reason}");
}
