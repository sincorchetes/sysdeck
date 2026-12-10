//! The program as the supervisor runs it, as far as it can go without root: it refuses wrong
//! arguments before anything else, and with the right ones it never serves a greeter unhardened.

use std::{
    io::Write,
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Output, Stdio},
    time::Duration,
};

use sysdeck_entry::protocol::{Event, Request, VERSION};

fn worker() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sysdeck-entry-worker"));
    command.env_clear().stderr(Stdio::piped());
    command
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn without_a_seat_it_says_how_it_is_run() {
    let output = worker().stdin(Stdio::null()).output().unwrap();

    assert!(!output.status.success());
    assert!(errors(&output).contains("usage"));
}

/// Locking the memory is refused to some users: then the worker must leave without a word to the
/// greeter. Where it is allowed it answers the hello and ends when the greeter hangs up.
#[test]
fn it_talks_to_the_greeter_on_its_input_only_once_hardened() {
    let (mut greeter, input) = UnixStream::pair().unwrap();
    greeter
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let child = worker()
        .args(["seat0", "1"])
        .stdin(Stdio::from(OwnedFd::from(input)))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut hello = Vec::new();
    Request::Hello { version: VERSION }
        .write(&mut hello)
        .unwrap();
    // A worker that already left refuses the write, which is one of the two ends looked for.
    let _ = greeter.write_all(&hello);

    let answer = Event::read(&mut greeter);
    drop(greeter);
    let output = child.wait_with_output().unwrap();

    match answer {
        Ok(event) => assert_eq!(event, Event::Hello { version: VERSION }),
        Err(_) => {
            assert!(!output.status.success(), "{}", errors(&output));
            assert!(!errors(&output).is_empty());
        }
    }
}
