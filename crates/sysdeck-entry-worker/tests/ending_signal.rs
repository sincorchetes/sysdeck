//! The signals themselves, in a program of their own: once they are watched, `SIGTERM` and
//! `SIGHUP` no longer end the process that is sent them, and that must not be so for the tests
//! of anything else. One test only, as the watch is for the whole process.

use std::{
    process::Command,
    sync::mpsc::{self, Sender},
    time::Duration,
};

use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use sysdeck_entry_worker::ending::{Ending, Machine, watch};

struct Told(Sender<&'static str>);

impl Machine for Told {
    fn hang_up(&mut self) {
        let _ = self.0.send("hang up");
    }

    fn end(&mut self, _: u32) {
        let _ = self.0.send("end");
    }
}

/// What the signals of a process are, as the kernel says: the ones it holds back and the ones
/// it does not answer.
fn signals_of(pid: &str) -> (String, String) {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let field = |name: &str| {
        let line = status.lines().find(|line| line.starts_with(name));
        line.and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or_else(|| panic!("{name} in {status}"))
            .to_owned()
    };
    (field("SigBlk:"), field("SigIgn:"))
}

#[test]
fn told_to_end_by_a_signal_the_worker_is_told_and_not_ended_and_what_it_starts_is_as_before() {
    let (told, heard) = mpsc::channel();
    watch(Ending::new(Told(told))).unwrap();
    let me = Pid::this();
    let soon = Duration::from_secs(10);

    kill(me, Signal::SIGTERM).unwrap();
    assert_eq!(heard.recv_timeout(soon), Ok("hang up"), "SIGTERM is heard");
    // Still here. And the second is another signal, which says the same.
    kill(me, Signal::SIGHUP).unwrap();
    assert!(
        heard.recv_timeout(Duration::from_millis(300)).is_err(),
        "asked already: the greeter is hung up on once"
    );

    // What a module of PAM starts from the worker must still end when it is told to: the
    // worker holds no signal back, and a program it starts is not handed the watch.
    let (held_back, _) = signals_of("self");
    assert_eq!(u64::from_str_radix(&held_back, 16), Ok(0), "{held_back}");
    let mut child = Command::new("sleep").arg("60").spawn().unwrap();
    let (held_back, unanswered) = signals_of(&child.id().to_string());
    let (term, hup) = (
        1_u64 << (Signal::SIGTERM as u64 - 1),
        1_u64 << (Signal::SIGHUP as u64 - 1),
    );
    let held_back = u64::from_str_radix(&held_back, 16).unwrap();
    let unanswered = u64::from_str_radix(&unanswered, 16).unwrap();
    assert_eq!(held_back & (term | hup), 0, "{held_back:x}");
    assert_eq!(unanswered & (term | hup), 0, "{unanswered:x}");
    kill(
        Pid::from_raw(i32::try_from(child.id()).unwrap()),
        Signal::SIGTERM,
    )
    .unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success(), "it ended on the signal");
}
