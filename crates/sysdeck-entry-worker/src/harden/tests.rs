use std::fs;

use rustix::process::dumpable_behavior;

use super::*;

const STARTED_WITH: Rlimit = Rlimit {
    current: Some(1000),
    maximum: None,
};

#[derive(Default)]
struct Fake {
    log: Vec<String>,
    fails: Option<&'static str>,
}

impl Fake {
    fn step(&mut self, name: &str, line: String) -> io::Result<()> {
        self.log.push(line);
        if self.fails == Some(name) {
            return Err(io::Error::other("refused"));
        }
        Ok(())
    }
}

impl Process for Fake {
    fn core_limit(&self) -> Rlimit {
        STARTED_WITH
    }

    fn set_core_limit(&mut self, limit: Rlimit) -> io::Result<()> {
        let line = format!("core {:?} {:?}", limit.current, limit.maximum);
        self.step("core", line)
    }

    fn forbid_dumps(&mut self) -> io::Result<()> {
        self.step("dumps", "no dumps".into())
    }

    fn lock_memory(&mut self) -> io::Result<()> {
        self.step("lock", "lock".into())
    }
}

#[test]
fn dumps_are_forbidden_and_memory_locked_and_the_core_limit_is_put_back_afterwards() {
    let mut process = Fake::default();

    let before = harden(&mut process).unwrap();
    before.restore(&mut process).unwrap();

    assert_eq!(
        process.log,
        [
            "no dumps",
            "core Some(0) None",
            "lock",
            "core Some(1000) None"
        ]
    );
}

#[test]
fn any_step_that_fails_stops_the_worker() {
    for (fails, done) in [("dumps", 1), ("core", 2), ("lock", 3)] {
        let mut process = Fake {
            fails: Some(fails),
            ..Fake::default()
        };

        assert!(harden(&mut process).is_err(), "{fails}");
        assert_eq!(process.log.len(), done, "{fails}");
    }
}

/// How much memory of this process is locked, in kibibytes.
fn locked() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmLck:"))
        .unwrap();
    line.trim().trim_end_matches(" kB").parse().unwrap()
}

/// On the process of the test itself. Locking all its memory is refused to a user with a low
/// `RLIMIT_MEMLOCK`: then it must say so and not pretend.
#[test]
fn the_real_process_does_what_it_says() {
    let mut process = ThisProcess;

    process.forbid_dumps().unwrap();
    assert_eq!(dumpable_behavior().unwrap(), DumpableBehavior::NotDumpable);

    let maximum = process.core_limit().maximum;
    let none = Rlimit {
        current: Some(0),
        maximum,
    };
    process.set_core_limit(none).unwrap();
    assert_eq!(process.core_limit().current, Some(0));

    let result = process.lock_memory();
    assert_eq!(result.is_ok(), locked() > 0);
    // Refused for want of memory or permission, never because what was asked makes no sense.
    if let Err(error) = result {
        assert_ne!(error.kind(), io::ErrorKind::InvalidInput);
    }
}
