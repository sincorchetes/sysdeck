use std::{io, os::unix::net::UnixStream, process::ExitStatus, time::Duration};

use super::*;

#[derive(Default)]
struct Fake {
    log: Vec<&'static str>,
    running: bool,
    fails: bool,
}

impl Fake {
    fn done(&mut self, what: &'static str) -> io::Result<()> {
        self.log.push(what);
        if self.fails {
            return Err(io::Error::other("no systemd"));
        }
        Ok(())
    }
}

impl Host for Fake {
    fn start_greeter(&mut self) -> io::Result<()> {
        self.done("greeter")
    }

    fn greeter_running(&mut self) -> bool {
        self.running
    }

    fn console(&mut self) -> io::Result<()> {
        self.done("console")
    }

    fn serve(&mut self, _: UnixStream) -> io::Result<ExitStatus> {
        unreachable!("nothing is connected")
    }

    fn pause(&mut self, _: Duration) {}
}

fn idle(watch: &mut Watch, host: &mut Fake, times: usize) -> String {
    let mut journal = Vec::new();
    for _ in 0..times {
        watch.idle(host, &mut journal);
    }
    String::from_utf8(journal).unwrap()
}

#[test]
fn a_greeter_that_runs_is_left_alone() {
    let mut host = Fake {
        running: true,
        ..Fake::default()
    };

    assert_eq!(idle(&mut Watch::default(), &mut host, 10), "");
    assert!(host.log.is_empty());
}

#[test]
fn a_greeter_that_will_not_stay_is_started_three_times_and_then_the_console_given_once() {
    let mut host = Fake::default();

    let journal = idle(&mut Watch::default(), &mut host, 10);

    assert_eq!(host.log, ["greeter", "greeter", "greeter", "console"]);
    assert!(journal.ends_with("the greeter is not running: giving the console back\n"));
}

#[test]
fn a_connection_forgets_what_came_before() {
    let mut host = Fake::default();
    let mut watch = Watch::default();
    idle(&mut watch, &mut host, 3);

    watch.connected();
    idle(&mut watch, &mut host, 3);

    assert!(!host.log.contains(&"console"));
}

#[test]
fn what_fails_is_written_down() {
    let mut host = Fake {
        fails: true,
        ..Fake::default()
    };

    let journal = idle(&mut Watch::default(), &mut host, 4);

    assert!(journal.contains("starting the greeter again failed: no systemd"));
    assert!(journal.contains("giving the console back failed: no systemd"));
}
