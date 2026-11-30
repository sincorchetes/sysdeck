use std::{
    os::unix::process::ExitStatusExt,
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};

use super::*;

/// A process that does nothing for a while, and kills it when the test ends.
struct Sleeper(Child);

impl Sleeper {
    fn new() -> Self {
        Self(Command::new("sleep").arg("30").spawn().unwrap())
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }

    fn started(&self) -> u64 {
        started_at(self.pid()).unwrap()
    }

    fn state(&self) -> Option<char> {
        let text = fs::read_to_string(format!("/proc/{}/stat", self.pid())).ok()?;
        parse::stat(&text).ok().map(|stat| stat.state)
    }

    /// The signal that ended the process. A signal that never came would leave the
    /// process running for ever, so the wait has a limit.
    fn exit_signal(&mut self) -> Option<i32> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status.signal();
            }
            assert!(Instant::now() < deadline, "the process did not end");
            sleep(Duration::from_millis(10));
        }
    }

    /// Waits for the process to show `state`, which signals take a moment to cause.
    fn waits_for(&self, state: char) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if self.state() == Some(state) {
                return true;
            }
            sleep(Duration::from_millis(10));
        }
        false
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn every_signal_has_its_own_name_and_the_names_read_back() {
    let names: Vec<&str> = Signal::ALL.iter().map(|s| s.name()).collect();
    assert_eq!(
        names,
        [
            "SIGTERM", "SIGKILL", "SIGHUP", "SIGINT", "SIGQUIT", "SIGSTOP", "SIGCONT", "SIGUSR1",
            "SIGUSR2"
        ]
    );
    for signal in Signal::ALL {
        assert_eq!(Signal::from_name(signal.name()), Some(signal));
    }
    assert_eq!(Signal::from_name("SIGSEGV"), None);
    assert_eq!(Signal::from_name("TERM"), None, "the full name is required");
}

#[test]
fn only_resuming_needs_no_confirmation() {
    for signal in Signal::ALL {
        assert_eq!(
            signal.needs_confirmation(),
            signal != Signal::Cont,
            "{signal:?}"
        );
    }
}

#[test]
fn the_signals_that_end_a_process_end_it_with_that_signal() {
    for (signal, number) in [
        (Signal::Term, 15),
        (Signal::Kill, 9),
        (Signal::Hup, 1),
        (Signal::Int, 2),
        (Signal::Usr1, 10),
        (Signal::Usr2, 12),
    ] {
        let mut sleeper = Sleeper::new();
        send(sleeper.pid(), sleeper.started(), signal).unwrap();
        assert_eq!(sleeper.exit_signal(), Some(number), "{signal:?}");
    }
}

#[test]
fn stopping_pauses_a_process_and_continuing_resumes_it() {
    let sleeper = Sleeper::new();
    send(sleeper.pid(), sleeper.started(), Signal::Stop).unwrap();
    assert!(sleeper.waits_for('T'), "it should be stopped");
    send(sleeper.pid(), sleeper.started(), Signal::Cont).unwrap();
    assert!(sleeper.waits_for('S'), "it should be running again");
}

#[test]
fn a_pid_that_now_belongs_to_another_process_is_left_alone() {
    let mut sleeper = Sleeper::new();
    let other_start = sleeper.started() + 1;

    let result = send(sleeper.pid(), other_start, Signal::Kill);

    assert_eq!(result, Err(SignalError::Gone));
    assert!(
        sleeper.0.try_wait().unwrap().is_none(),
        "it must still be alive"
    );
}

#[test]
fn a_process_that_has_ended_is_gone() {
    let mut sleeper = Sleeper::new();
    let (pid, started) = (sleeper.pid(), sleeper.started());
    sleeper.0.kill().unwrap();
    sleeper.0.wait().unwrap();

    assert_eq!(send(pid, started, Signal::Term), Err(SignalError::Gone));
}

#[test]
fn a_pid_that_cannot_exist_is_gone() {
    assert_eq!(send(0, 1, Signal::Term), Err(SignalError::Gone));
    assert_eq!(send(u32::MAX, 1, Signal::Term), Err(SignalError::Gone));
}

#[test]
fn process_one_is_never_signalled() {
    for signal in Signal::ALL {
        assert_eq!(
            send(1, 0, signal),
            Err(SignalError::Protected),
            "{signal:?}"
        );
    }
}

#[test]
fn the_kernels_refusals_are_told_apart() {
    assert_eq!(error_of(Errno::SRCH), SignalError::Gone);
    assert_eq!(error_of(Errno::PERM), SignalError::NotPermitted);
    assert!(matches!(error_of(Errno::INVAL), SignalError::Failed(_)));
}

#[test]
fn the_start_time_of_a_process_that_does_not_exist_is_unknown() {
    assert_eq!(started_at(u32::MAX), None);
}

#[test]
fn every_failure_explains_itself() {
    let cases = [
        (SignalError::Gone, "the process is gone"),
        (
            SignalError::NotPermitted,
            "not permitted to signal the process",
        ),
        (SignalError::Protected, "process 1 is never signalled"),
        (SignalError::Denied, "the authorization was refused"),
        (
            SignalError::Failed("boom".into()),
            "could not signal the process: boom",
        ),
    ];
    for (error, want) in cases {
        assert_eq!(error.to_string(), want);
    }
}
