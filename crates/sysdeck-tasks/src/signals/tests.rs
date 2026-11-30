use std::{
    fs,
    os::unix::process::ExitStatusExt,
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};

use sysdeck_core::host::process::parse;

use super::*;

/// A process that does nothing for a while, and kills it when the test ends.
struct Sleeper(Child);

impl Sleeper {
    fn new() -> Self {
        Self(Command::new("sleep").arg("30").spawn().unwrap())
    }

    fn target(&self, name: &str) -> Target {
        let pid = self.0.id();
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        Target {
            pid,
            start_ticks: parse::stat(&stat).unwrap().start_ticks,
            name: name.into(),
        }
    }

    /// The signal that ended it; the wait has a limit, in case none came.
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
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_kernel_signals_the_process_it_is_asked_to() {
    let mut sleeper = Sleeper::new();
    let target = sleeper.target("sleep");

    assert_eq!(Kernel.send(&target, Signal::Term), Ok(()));

    assert_eq!(sleeper.exit_signal(), Some(15));
}

#[test]
fn the_kernel_leaves_alone_a_process_that_is_not_the_one_named() {
    let mut sleeper = Sleeper::new();
    let mut target = sleeper.target("sleep");
    target.start_ticks += 1;

    assert_eq!(Kernel.send(&target, Signal::Kill), Err(SignalError::Gone));

    assert!(
        sleeper.0.try_wait().unwrap().is_none(),
        "it must still be alive"
    );
}
