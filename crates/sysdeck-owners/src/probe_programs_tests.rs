//! The question "which program is this process" through the channel, with the probe's side served
//! by a thread of the test: what it says, and what a broken end does to the service.

use std::{
    os::fd::{AsFd, OwnedFd},
    path::Path,
    process::Command,
    thread::{self, JoinHandle},
    time::Duration,
};

use rustix::process::{Pid, PidfdFlags, getpid, pidfd_open};

use crate::{
    Probe, Unidentified, channel,
    serve::{Ended, serve},
    wire,
};

fn pidfd_of(pid: u32) -> OwnedFd {
    pidfd_open(Pid::from_raw(pid as i32).unwrap(), PidfdFlags::empty()).unwrap()
}

fn my_pid() -> u32 {
    getpid().as_raw_nonzero().get() as u32
}

/// A probe of programs (it has no owners) that is served by a thread.
fn probe_of_programs() -> (Probe, JoinHandle<Ended>) {
    let (ours, theirs) = channel::pair().unwrap();
    channel::bound_the_wait(&ours, Duration::from_secs(5)).unwrap();
    let served = thread::spawn(move || serve(&theirs, Path::new("/proc"), 0, &[]));
    (Probe::over(ours, None), served)
}

#[test]
fn a_process_is_its_file_and_what_the_file_holds() {
    let (probe, _) = probe_of_programs();
    let program = probe.program(my_pid(), pidfd_of(my_pid()).as_fd()).unwrap();
    let exe = std::env::current_exe().unwrap();
    assert_eq!(program.exe, exe.to_str().unwrap());
    assert_ne!(program.hash, [0; 32]);
    // The same again: the channel serves more than one question.
    let again = probe.program(my_pid(), pidfd_of(my_pid()).as_fd()).unwrap();
    assert_eq!(again, program);
}

#[test]
fn a_pid_that_is_not_the_one_of_the_descriptor_is_gone() {
    let (probe, _) = probe_of_programs();
    let other = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = other.id();
    let guard = Reaped(other);
    assert_eq!(
        probe.program(pid, pidfd_of(my_pid()).as_fd()),
        Err(Unidentified::Gone)
    );
    drop(guard);
    // Asking wrongly did no harm to the probe.
    assert!(probe.program(my_pid(), pidfd_of(my_pid()).as_fd()).is_ok());
}

struct Reaped(std::process::Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_process_that_exited_is_gone_even_if_its_descriptor_is_held() {
    let (probe, _) = probe_of_programs();
    let mut child = Command::new("sleep").arg("30").spawn().unwrap();
    let (pid, pidfd) = (child.id(), pidfd_of(child.id()));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(probe.program(pid, pidfd.as_fd()), Err(Unidentified::Gone));
    assert!(probe.program(my_pid(), pidfd_of(my_pid()).as_fd()).is_ok());
}

#[test]
fn a_probe_that_is_gone_tells_no_program() {
    let probe = Probe::gone();
    assert_eq!(
        probe.program(my_pid(), pidfd_of(my_pid()).as_fd()),
        Err(Unidentified::Gone)
    );
}

#[test]
fn a_probe_of_programs_refuses_every_question_of_the_owners() {
    let (probe, _) = probe_of_programs();
    let me = my_pid();
    assert_eq!(
        probe.identify(me, pidfd_of(me).as_fd()),
        Err(crate::Denied::NotOwner(
            std::env::current_exe().unwrap().display().to_string()
        ))
    );
}

#[test]
fn a_probe_that_says_what_it_should_not_is_given_up() {
    let long = vec![3u8; crate::program_wire::REPLY_MOST + 1];
    for reply in [vec![9u8], vec![3, 1, 2], vec![4, 0], long] {
        let (ours, theirs) = channel::pair().unwrap();
        channel::bound_the_wait(&ours, Duration::from_millis(500)).unwrap();
        let probe = Probe::over(ours, None);
        let liar = thread::spawn(move || {
            let mut buffer = [0; 16];
            let _ = channel::receive(&theirs, &mut buffer);
            let _ = channel::send(&theirs, &reply, None);
            theirs
        });
        let me = my_pid();
        assert_eq!(
            probe.program(me, pidfd_of(me).as_fd()),
            Err(Unidentified::Gone)
        );
        let _theirs = liar.join().unwrap();
        assert!(probe.is_gone());
    }
}

#[test]
fn a_question_that_is_not_one_ends_the_conversation() {
    let (ours, theirs) = channel::pair().unwrap();
    let served = thread::spawn(move || serve(&theirs, Path::new("/proc"), 0, &[]));
    let mut other = wire::request(1);
    other[3] = b'9';
    channel::send(&ours, &other, Some(pidfd_of(my_pid()).as_fd())).unwrap();
    assert_eq!(served.join().unwrap(), Ended::Refused);
}
