use std::process::{Child, Command};

use rustix::process::{geteuid, getpriority_process};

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

    fn nice(&self) -> i32 {
        let pid = Pid::from_raw(i32::try_from(self.pid()).unwrap());
        getpriority_process(pid).unwrap()
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn nice(value: i32) -> Nice {
    Nice::from_value(value).unwrap()
}

#[test]
fn only_the_values_of_the_menu_are_niceness_values() {
    for n in Nice::ALL {
        assert_eq!(Nice::from_value(n.value()), Some(n));
    }
    for outside in [-21, -19, 1, 20, i32::MIN, i32::MAX] {
        assert_eq!(Nice::from_value(outside), None, "{outside}");
    }
}

#[test]
fn the_menu_goes_from_the_greediest_to_the_politest() {
    let values: Vec<i32> = Nice::ALL.iter().map(|n| n.value()).collect();
    assert_eq!(values, [-20, -15, -10, -5, 0, 5, 10, 15, 19]);
}

#[test]
fn only_asking_for_more_than_the_default_needs_confirmation() {
    for n in Nice::ALL {
        assert_eq!(n.needs_confirmation(), n.value() < 0, "{n:?}");
    }
}

#[test]
fn a_process_can_be_made_politer() {
    let sleeper = Sleeper::new();
    set_nice(sleeper.pid(), sleeper.started(), nice(10)).unwrap();
    assert_eq!(sleeper.nice(), 10);
}

#[test]
fn asking_for_more_than_the_user_may_is_refused_unless_root() {
    let sleeper = Sleeper::new();
    set_nice(sleeper.pid(), sleeper.started(), nice(10)).unwrap();

    let result = set_nice(sleeper.pid(), sleeper.started(), nice(-5));

    if geteuid().is_root() {
        assert_eq!(result, Ok(()));
        assert_eq!(sleeper.nice(), -5);
    } else {
        assert_eq!(result, Err(PriorityError::NotPermitted));
        assert_eq!(sleeper.nice(), 10, "a refused change leaves it as it was");
    }
}

#[test]
fn a_pid_that_now_belongs_to_another_process_is_left_alone() {
    let sleeper = Sleeper::new();
    let before = sleeper.nice();

    let result = set_nice(sleeper.pid(), sleeper.started() + 1, nice(15));

    assert_eq!(result, Err(PriorityError::Gone));
    assert_eq!(sleeper.nice(), before);
}

#[test]
fn a_process_that_has_ended_is_gone() {
    let mut sleeper = Sleeper::new();
    let (pid, started) = (sleeper.pid(), sleeper.started());
    sleeper.0.kill().unwrap();
    sleeper.0.wait().unwrap();

    assert_eq!(set_nice(pid, started, nice(5)), Err(PriorityError::Gone));
}

#[test]
fn a_pid_that_cannot_exist_is_gone() {
    assert_eq!(set_nice(0, 1, nice(5)), Err(PriorityError::Gone));
    assert_eq!(set_nice(u32::MAX, 1, nice(5)), Err(PriorityError::Gone));
}

#[test]
fn the_kernels_refusals_are_told_apart() {
    assert_eq!(error_of(Errno::SRCH), PriorityError::Gone);
    assert_eq!(error_of(Errno::PERM), PriorityError::NotPermitted);
    assert_eq!(error_of(Errno::ACCESS), PriorityError::NotPermitted);
    assert!(matches!(error_of(Errno::INVAL), PriorityError::Failed(_)));
}

#[test]
fn every_failure_explains_itself() {
    let cases = [
        (PriorityError::Gone, "the process is gone"),
        (
            PriorityError::NotPermitted,
            "not permitted to change the process",
        ),
        (PriorityError::Denied, "the authorization was refused"),
        (
            PriorityError::Failed("boom".into()),
            "could not change the process: boom",
        ),
    ];
    for (error, want) in cases {
        assert_eq!(error.to_string(), want);
    }
}
