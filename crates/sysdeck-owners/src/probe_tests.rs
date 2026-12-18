//! The channel to the probe, with the probe's side served by a thread of the test: what it says
//! of programs, and what a hostile or broken end of the channel does to the service.

use std::{
    os::fd::{AsFd, OwnedFd},
    path::Path,
    process::Command,
    thread::{self, JoinHandle},
    time::Duration,
};

use rustix::process::{Pid, PidfdFlags, getpid, pidfd_open};

use crate::{
    Denied, Probe, channel,
    channel::Received,
    serve::{Ended, serve},
    wire,
};

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

/// This test program's own file name, which is what it is told by.
fn this_program() -> String {
    let exe = std::env::current_exe().unwrap();
    exe.file_name().unwrap().to_str().unwrap().to_owned()
}

fn pidfd_of(pid: u32) -> OwnedFd {
    pidfd_open(Pid::from_raw(pid as i32).unwrap(), PidfdFlags::empty()).unwrap()
}

/// A probe that knows `names` and is served by a thread, which says how it ended.
fn probe_of(names: Vec<String>) -> (Probe, JoinHandle<Ended>) {
    let (ours, theirs) = channel::pair().unwrap();
    channel::bound_the_wait(&ours, Duration::from_millis(500)).unwrap();
    let served = thread::spawn(move || {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        serve(&theirs, Path::new("/proc"), me(), &names)
    });
    (Probe::over(ours, None), served)
}

fn identify_myself(probe: &Probe) -> Result<(), Denied> {
    let pid = getpid().as_raw_nonzero().get() as u32;
    probe.identify(pid, pidfd_of(pid).as_fd())
}

#[test]
fn a_program_that_is_named_and_kept_is_told_through_the_channel_more_than_once() {
    let (probe, _) = probe_of(vec![this_program()]);
    assert_eq!(identify_myself(&probe), Ok(()));
    assert_eq!(identify_myself(&probe), Ok(()));
}

#[test]
fn a_program_with_another_name_is_refused_with_the_path_it_runs() {
    let (probe, _) = probe_of(vec!["sysdeck".into()]);
    let Err(Denied::NotOwner(path)) = identify_myself(&probe) else {
        panic!("this program is not called sysdeck");
    };
    assert!(path.ends_with(&this_program()), "{path}");
}

#[test]
fn a_pid_that_is_not_the_one_of_the_descriptor_is_not_told() {
    let (probe, _) = probe_of(vec![this_program()]);
    let mine = getpid().as_raw_nonzero().get() as u32;
    let other = Command::new("sleep").arg("30").spawn().unwrap();
    let mut other = scopeguard(other);
    let answer = probe.identify(other.0.id(), pidfd_of(mine).as_fd());
    assert_eq!(answer, Err(Denied::Unknown));
    // The other way round: the descriptor of the other one with my pid.
    assert_eq!(
        probe.identify(mine, pidfd_of(other.0.id()).as_fd()),
        Err(Denied::Unknown)
    );
    other.0.kill().unwrap();
}

/// Kills and waits for a child that the test leaves.
struct Reaped(std::process::Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn scopeguard(child: std::process::Child) -> Reaped {
    Reaped(child)
}

#[test]
fn a_process_that_exited_is_not_told_even_if_its_descriptor_is_held() {
    let (probe, _) = probe_of(vec![this_program()]);
    let mut child = Command::new("sleep").arg("30").spawn().unwrap();
    let (pid, pidfd) = (child.id(), pidfd_of(child.id()));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(probe.identify(pid, pidfd.as_fd()), Err(Denied::Unknown));
    // Asking about it did no harm to the probe.
    assert_eq!(identify_myself(&probe), Ok(()));
}

/// The hostile end: sends what it is told to, with or without a descriptor.
fn raw(message: &[u8], fd: Option<OwnedFd>) -> Ended {
    let (ours, theirs) = channel::pair().unwrap();
    let served = thread::spawn(move || serve(&theirs, Path::new("/proc"), me(), &["x"]));
    channel::send(&ours, message, fd.as_ref().map(AsFd::as_fd)).unwrap();
    let ended = served.join().unwrap();
    assert!(matches!(
        channel::receive(&ours, &mut [0; 8]),
        Ok(Received::Closed)
    ));
    ended
}

fn some_pidfd() -> Option<OwnedFd> {
    Some(pidfd_of(getpid().as_raw_nonzero().get() as u32))
}

#[test]
fn a_request_that_is_not_one_ends_the_conversation_without_an_answer() {
    let good = wire::request(1);
    let mut longer = good.to_vec();
    longer.push(0);
    let mut bad_magic = good;
    bad_magic[1] = b'?';
    for message in [
        &good[..4][..],
        &good[..7],
        &longer,
        &bad_magic,
        &[0u8; 200],
        &[0u8; 1],
    ] {
        assert_eq!(raw(message, some_pidfd()), Ended::Refused, "{message:?}");
    }
}

#[test]
fn a_request_without_a_descriptor_ends_the_conversation() {
    assert_eq!(raw(&wire::request(1), None), Ended::Refused);
}

#[test]
fn a_closed_channel_ends_the_probe_at_once() {
    let (ours, theirs) = channel::pair().unwrap();
    let served = thread::spawn(move || serve(&theirs, Path::new("/proc"), me(), &["x"]));
    drop(ours);
    assert_eq!(served.join().unwrap(), Ended::Closed);
}

#[test]
fn a_probe_that_is_gone_tells_nobody() {
    let probe = Probe::gone();
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
}

#[test]
fn a_probe_that_dies_in_the_middle_of_a_request_is_given_up_for_good() {
    let (ours, theirs) = channel::pair().unwrap();
    channel::bound_the_wait(&ours, Duration::from_millis(500)).unwrap();
    let probe = Probe::over(ours, None);
    let dying = thread::spawn(move || {
        let mut buffer = [0; 16];
        let _ = channel::receive(&theirs, &mut buffer);
        // It dies with the request read and no answer.
    });
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
    dying.join().unwrap();
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
}

#[test]
fn a_probe_that_does_not_answer_in_time_is_given_up() {
    let (ours, theirs) = channel::pair().unwrap();
    channel::bound_the_wait(&ours, Duration::from_millis(100)).unwrap();
    let probe = Probe::over(ours, None);
    let answer = identify_myself(&probe);
    assert_eq!(answer, Err(Denied::Unknown));
    // It answers later, but nobody listens any more: the probe is not restarted or retried.
    let mut buffer = [0; 16];
    assert!(matches!(
        channel::receive(&theirs, &mut buffer),
        Ok(Received::Message { .. })
    ));
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
    assert!(matches!(
        channel::receive(&theirs, &mut buffer),
        Ok(Received::Closed)
    ));
}

#[test]
fn a_probe_that_says_what_it_should_not_is_given_up() {
    for reply in [vec![9u8], vec![0u8, 1], vec![], vec![1, 0xff]] {
        let (ours, theirs) = channel::pair().unwrap();
        channel::bound_the_wait(&ours, Duration::from_millis(500)).unwrap();
        let probe = Probe::over(ours, None);
        let liar = thread::spawn(move || {
            let mut buffer = [0; 16];
            let _ = channel::receive(&theirs, &mut buffer);
            let _ = channel::send(&theirs, &reply, None);
            theirs
        });
        assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
        let _theirs = liar.join().unwrap();
        assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
    }
}

#[test]
fn a_reply_that_carries_a_descriptor_or_is_too_long_is_given_up() {
    let long = vec![1u8; wire::REPLY_MOST + 1];
    for (reply, fd) in [(vec![0u8], some_pidfd()), (long, None)] {
        let (ours, theirs) = channel::pair().unwrap();
        channel::bound_the_wait(&ours, Duration::from_millis(500)).unwrap();
        let probe = Probe::over(ours, None);
        let liar = thread::spawn(move || {
            let mut buffer = [0; 16];
            let _ = channel::receive(&theirs, &mut buffer);
            let _ = channel::send(&theirs, &reply, fd.as_ref().map(AsFd::as_fd));
            theirs
        });
        assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
        let _theirs = liar.join().unwrap();
    }
}

#[test]
fn a_message_that_does_not_fit_or_carries_two_descriptors_is_refused_by_the_channel() {
    let (ours, theirs) = channel::pair().unwrap();
    channel::send(&ours, &[7u8; 20], None).unwrap();
    assert!(matches!(
        channel::receive(&theirs, &mut [0; 16]),
        Ok(Received::Refused)
    ));
    let (first, second) = (some_pidfd().unwrap(), some_pidfd().unwrap());
    let fds = [first.as_fd(), second.as_fd()];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
    ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&fds));
    rustix::net::sendmsg(
        &ours,
        &[std::io::IoSlice::new(&[1u8; 4])],
        &mut ancillary,
        rustix::net::SendFlags::NOSIGNAL,
    )
    .unwrap();
    let got = channel::receive(&theirs, &mut [0; 16]);
    assert!(matches!(got, Ok(Received::Refused)), "{got:?}");
}

#[test]
fn a_probe_that_is_given_up_says_so_and_is_ended_when_it_is_dropped() {
    let (ours, theirs) = channel::pair().unwrap();
    channel::bound_the_wait(&ours, Duration::from_millis(100)).unwrap();
    let child = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = child.id();
    let probe = Probe::over(ours, Some(child));
    assert!(!probe.is_gone());
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
    assert!(probe.is_gone(), "no answer in time: given up for good");
    drop(probe);
    drop(theirs);
    assert!(
        !Path::new(&format!("/proc/{pid}")).exists(),
        "the probe was killed and waited for"
    );
}

#[test]
fn a_probe_that_is_dropped_while_well_ends_its_process() {
    let (ours, _theirs) = channel::pair().unwrap();
    let child = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = child.id();
    drop(Probe::over(ours, Some(child)));
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
}
