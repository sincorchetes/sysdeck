use std::{io, os::unix::net::UnixStream, process::ExitStatus};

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

/// Looks at each of these seconds after `start`.
fn look(watch: &mut Watch, host: &mut Fake, start: Instant, seconds: &[u64]) -> String {
    let mut journal = Vec::new();
    for &second in seconds {
        watch.look(host, start + Duration::from_secs(second), &mut journal);
    }
    String::from_utf8(journal).unwrap()
}

#[test]
fn a_greeter_that_runs_is_left_alone() {
    let mut host = Fake {
        running: true,
        ..Fake::default()
    };

    let journal = look(
        &mut Watch::default(),
        &mut host,
        Instant::now(),
        &[0, 5, 10],
    );

    assert_eq!(journal, "");
    assert!(host.log.is_empty());
}

#[test]
fn a_greeter_that_will_not_stay_is_started_three_times_and_then_the_console_given_once() {
    let mut host = Fake::default();

    let seconds = [0, 5, 10, 15, 20, 200];
    let journal = look(&mut Watch::default(), &mut host, Instant::now(), &seconds);

    assert_eq!(host.log, ["greeter", "greeter", "greeter", "console"]);
    assert!(journal.ends_with("the greeter is not running: giving the console back\n"));
}

#[test]
fn restarts_older_than_a_minute_are_forgotten() {
    let mut host = Fake::default();
    let seconds = [0, 5, 10, 60, 65, 70];

    look(&mut Watch::default(), &mut host, Instant::now(), &seconds);

    assert_eq!(host.log, ["greeter"; 6]);
}

#[test]
fn what_fails_is_written_down() {
    let mut host = Fake {
        fails: true,
        ..Fake::default()
    };

    let journal = look(
        &mut Watch::default(),
        &mut host,
        Instant::now(),
        &[0, 5, 10, 15],
    );

    assert!(journal.contains("starting the greeter again failed: no systemd"));
    assert!(journal.contains("giving the console back failed: no systemd"));
}

#[test]
fn a_start_after_a_session_is_not_a_crash_however_many_sessions_there_are() {
    let mut host = Fake::default();
    let mut watch = Watch::default();
    let start = Instant::now();
    let mut journal = Vec::new();
    // Ten sessions in fifty seconds: each ends, and the greeter comes back each time.
    for second in (0..50).step_by(5) {
        watch.ended(Some(Ended::LoggedIn));
        watch.look(&mut host, start + Duration::from_secs(second), &mut journal);
    }
    assert_eq!(host.log, ["greeter"; 10]);
    let journal = String::from_utf8(journal).unwrap();
    assert_eq!(
        journal
            .matches("a session ended: starting the greeter")
            .count(),
        10
    );
    assert!(!journal.contains("console"), "{journal}");
}

#[test]
fn a_session_excuses_one_start_only_and_crashes_after_it_still_count() {
    let mut host = Fake::default();
    let mut watch = Watch::default();
    let start = Instant::now();
    watch.ended(Some(Ended::LoggedIn));
    let journal = look(&mut watch, &mut host, start, &[0, 5, 10, 15, 20]);
    assert_eq!(
        host.log,
        ["greeter", "greeter", "greeter", "greeter", "console"]
    );
    assert!(journal.ends_with("giving the console back\n"), "{journal}");
}

#[test]
fn a_session_owed_while_the_greeter_runs_is_not_kept_for_a_later_crash() {
    let mut host = Fake {
        running: true,
        ..Fake::default()
    };
    let mut watch = Watch::default();
    let start = Instant::now();
    watch.ended(Some(Ended::LoggedIn));
    look(&mut watch, &mut host, start, &[0]);
    host.running = false;
    look(&mut watch, &mut host, start, &[5, 10, 15, 20]);
    assert_eq!(host.log, ["greeter", "greeter", "greeter", "console"]);
}

#[test]
fn once_the_console_is_given_a_session_does_not_bring_the_greeter_back() {
    let mut host = Fake::default();
    let mut watch = Watch::default();
    let start = Instant::now();
    look(&mut watch, &mut host, start, &[0, 5, 10, 15]);
    watch.ended(Some(Ended::LoggedIn));
    look(&mut watch, &mut host, start, &[20]);
    assert_eq!(host.log, ["greeter", "greeter", "greeter", "console"]);
}

#[test]
fn a_start_after_a_session_that_fails_is_written_down() {
    let mut host = Fake {
        fails: true,
        ..Fake::default()
    };
    let mut watch = Watch::default();
    watch.ended(Some(Ended::LoggedIn));
    let journal = look(&mut watch, &mut host, Instant::now(), &[0]);
    assert!(
        journal.contains("starting the greeter failed: no systemd"),
        "{journal}"
    );
}

/// A worker whose session failed after the login had stopped the greeter too: three of them in
/// a minute are no crashes, and do not give the console back for good.
#[test]
fn a_login_whose_session_failed_excuses_the_start_after_it() {
    let mut host = Fake::default();
    let mut watch = Watch::default();
    let start = Instant::now();
    let mut journal = Vec::new();
    for second in [0, 5, 10, 15] {
        watch.ended(Some(Ended::LoggedInThenFailed));
        watch.look(&mut host, start + Duration::from_secs(second), &mut journal);
    }
    assert_eq!(host.log, ["greeter"; 4]);
}

#[test]
fn only_a_login_excuses_a_start() {
    for how in [None, Some(Ended::Nobody)] {
        let mut host = Fake::default();
        let mut watch = Watch::default();
        watch.ended(how);
        look(&mut watch, &mut host, Instant::now(), &[0, 5, 10, 15]);
        assert_eq!(
            host.log,
            ["greeter", "greeter", "greeter", "console"],
            "{how:?}"
        );
    }
}
