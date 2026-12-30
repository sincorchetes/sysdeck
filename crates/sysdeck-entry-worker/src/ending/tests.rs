use std::{
    io::Read,
    os::unix::process::ExitStatusExt,
    process::{Child, Command, ExitStatus},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::*;

/// A machine that writes down what it is asked to do.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<String>>>);

impl Written {
    fn done(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl Machine for Written {
    fn hang_up(&mut self) {
        self.0.lock().unwrap().push("hang up".to_owned());
    }

    fn end(&mut self, session: u32) {
        self.0.lock().unwrap().push(format!("end {session}"));
    }
}

const SOON: Duration = Duration::from_secs(5);

/// A process that does nothing for a minute, and is gone with the test however the test ends.
struct Sleeper(Child);

impl Sleeper {
    fn start() -> Self {
        Self(Command::new("sleep").arg("60").spawn().unwrap())
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// How a process ended, if it did soon. One that did not is killed, so that nothing is left
/// behind, and the test fails.
fn ended_soon(child: &mut Child) -> ExitStatus {
    let until = Instant::now() + SOON;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > until {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the process was not told to end");
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn ending() -> (Ending<Written>, Written) {
    let written = Written::default();
    (Ending::new(written.clone()), written)
}

#[test]
fn told_to_end_while_it_talks_it_hangs_up_on_the_greeter_once() {
    let (ending, written) = ending();

    ending.asked();
    ending.asked();

    assert_eq!(written.done(), ["hang up"]);
}

#[test]
fn told_to_end_while_a_session_runs_it_ends_that_session() {
    let (ending, written) = ending();
    ending.running(4242);

    ending.asked();

    assert_eq!(written.done(), ["end 4242"]);
}

#[test]
fn a_session_that_starts_after_it_was_told_to_end_is_ended_at_once() {
    let (ending, written) = ending();
    ending.asked();

    ending.running(4242);

    assert_eq!(written.done(), ["hang up", "end 4242"]);
}

#[test]
fn a_session_that_starts_when_nobody_asked_is_left_alone() {
    let (ending, written) = ending();

    ending.running(4242);

    assert!(written.done().is_empty());
}

#[test]
fn once_the_session_is_over_nothing_is_ended_whoever_has_its_number_now() {
    let (ending, written) = ending();
    ending.running(4242);
    ending.over();

    ending.asked();

    assert!(written.done().is_empty());
}

#[test]
fn it_is_told_again_while_the_session_runs_and_tells_it_again() {
    let (ending, written) = ending();
    ending.running(7);

    ending.asked();
    ending.asked();

    assert_eq!(written.done(), ["end 7", "end 7"]);
}

#[test]
fn the_same_ending_is_seen_from_every_copy_of_it() {
    let (ending, written) = ending();
    let heard_by_the_signals = ending.clone();
    ending.running(9);

    heard_by_the_signals.asked();

    assert_eq!(written.done(), ["end 9"]);
}

#[test]
fn a_launcher_that_nobody_watches_tells_nobody() {
    Unwatched.running(1);
    Unwatched.over();
}

#[test]
fn hanging_up_ends_what_the_worker_reads_of_the_greeter() {
    let (worker, greeter) = UnixStream::pair().unwrap();
    let mut reading = worker.try_clone().unwrap();
    // A greeter that was not hung up on is a test that fails, not one that waits for ever.
    reading.set_read_timeout(Some(SOON)).unwrap();
    let mut system = System::new(worker);

    system.hang_up();

    let mut read = [0u8; 8];
    assert_eq!(reading.read(&mut read).unwrap(), 0, "the end of the stream");
    // A greeter that is gone already is not an error.
    drop(greeter);
    system.hang_up();
}

#[test]
fn ending_a_session_tells_its_process_to_end_and_no_other() {
    let mut session = Sleeper::start();
    let mut another = Sleeper::start();
    let (worker, _greeter) = UnixStream::pair().unwrap();
    let mut system = System::new(worker);

    system.hold(session.0.id());
    // Another number is not the session that is held: nothing is signalled.
    system.end(another.0.id());
    std::thread::sleep(SOON);
    assert!(
        session.0.try_wait().unwrap().is_none(),
        "the session still runs"
    );
    system.end(session.0.id());

    let status = ended_soon(&mut session.0);
    assert_eq!(status.signal(), Some(Signal::TERM.as_raw()));
    assert!(another.0.try_wait().unwrap().is_none(), "it still runs");
}

#[test]
fn a_session_that_is_not_held_or_was_let_go_is_never_signalled_by_its_number() {
    let mut session = Sleeper::start();
    let (worker, _greeter) = UnixStream::pair().unwrap();
    let mut system = System::new(worker);
    // Never held: its number alone is nothing to signal (finding A-38).
    system.end(session.0.id());
    system.hold(session.0.id());
    system.release();
    system.end(session.0.id());
    std::thread::sleep(SOON);
    assert!(session.0.try_wait().unwrap().is_none(), "it still runs");
}

/// Looked at as numbers and never sent: zero would be the group of whoever runs the tests.
#[test]
fn only_the_number_of_one_process_is_ever_held() {
    let pid = |raw| Pid::from_raw(raw);
    assert_eq!(one_process(4242), pid(4242));
    assert_eq!(one_process(1), pid(1));
    assert_eq!(one_process(0), None, "the group of the caller");
    assert_eq!(one_process(u32::MAX), None, "-1 is every process");
    assert_eq!(one_process(i32::MAX as u32 + 1), None, "a negative number");
    assert_eq!(one_process(i32::MAX as u32), pid(i32::MAX));
}
