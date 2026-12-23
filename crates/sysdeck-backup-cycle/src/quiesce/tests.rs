#![allow(clippy::unwrap_used)]

//! The client against a unit that says what it is told to, over a real unix socket.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use sysdeck_backup_snap::LvmName;
use sysdeck_libvirt::sample_uuid;
use sysdeck_testutil::TempDir;

use sysdeck_backup_guest::MAX_REPLY;

use super::socket::{FREEZE_REPLY_WAIT, THAW_REPLY_WAIT, WRITE_WAIT};
use super::*;

const SHORT: Duration = Duration::from_millis(150);

enum Step {
    /// Writes these bytes.
    Say(String),
    /// Reads a line and keeps it.
    Hear,
    Pause(u64),
    /// Closes the connection.
    Close,
}

fn say(text: &str) -> Step {
    Step::Say(text.to_owned())
}

/// A unit with a script. What it heard is given back, and `<eof>` if the client closed after the script.
fn unit(steps: Vec<Step>) -> (TempDir, PathBuf, JoinHandle<Vec<String>>) {
    let dir = TempDir::new("cycle-quiesce");
    let path = dir.path().join("s.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut heard = Vec::new();
        for step in steps {
            match step {
                Step::Say(text) => {
                    let _ = stream.write_all(text.as_bytes());
                }
                Step::Hear => {
                    let mut line = String::new();
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let _ = reader.read_line(&mut line);
                    heard.push(line.trim_end().to_owned());
                }
                Step::Pause(ms) => std::thread::sleep(Duration::from_millis(ms)),
                Step::Close => return heard,
            }
        }
        let mut rest = Vec::new();
        if stream.read_to_end(&mut rest).is_ok() {
            heard.push("<eof>".to_owned());
        }
        heard
    });
    (dir, path, thread)
}

fn run_and_source() -> (RunId, Source) {
    let source = Source::Lvm {
        vg: LvmName::new("vg0").unwrap(),
        lv: LvmName::new("vms").unwrap(),
    };
    (RunId::new(0xab), source)
}

fn ask(path: &PathBuf) -> Result<Froze, Stop> {
    let (run, source) = run_and_source();
    SocketFreezer::new(path)
        .waits(SHORT, SHORT)
        .freeze(run, &source)
}

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&sample_uuid(index)).unwrap()
}

#[test]
fn a_freeze_says_the_run_and_the_source_and_the_thaw_is_asked_for_by_name() {
    let (_dir, path, unit) = unit(vec![
        Step::Hear,
        say("ready 2\n"),
        Step::Hear,
        say("thawed\n"),
    ]);
    let Ok(Froze::Ready { frozen, hold }) = ask(&path) else {
        panic!("not ready");
    };
    assert_eq!(frozen, 2);
    assert_eq!(hold.thaw(), Thawed::Thawed);
    assert_eq!(
        unit.join().unwrap(),
        ["freeze 00000000000000ab vg0/vms", "thaw", "<eof>"]
    );
}

#[test]
fn every_way_the_thaw_can_end_is_said_as_it_was() {
    let cases = [
        ("thaw_failed 1\n", Thawed::ThawFailed(1)),
        ("deadline\n", Thawed::Deadline),
        ("hello\n", Thawed::Lost),
        ("ready 1\n", Thawed::Lost),
        ("\n", Thawed::Lost),
    ];
    for (reply, expected) in cases {
        let (_dir, path, _unit) = unit(vec![Step::Hear, say("ready 1\n"), Step::Hear, say(reply)]);
        let Ok(Froze::Ready { hold, .. }) = ask(&path) else {
            panic!("not ready");
        };
        assert_eq!(hold.thaw(), expected, "{reply:?}");
    }
}

#[test]
fn a_unit_that_goes_or_stays_silent_after_ready_leaves_the_thaw_lost_in_time() {
    let (_dir, path, _unit) = unit(vec![Step::Hear, say("ready 1\n"), Step::Close]);
    let Ok(Froze::Ready { hold, .. }) = ask(&path) else {
        panic!("not ready");
    };
    assert_eq!(hold.thaw(), Thawed::Lost);

    let (_dir, path, _unit) = unit(vec![
        Step::Hear,
        say("ready 1\n"),
        Step::Hear,
        Step::Pause(600),
    ]);
    let Ok(Froze::Ready { hold, .. }) = ask(&path) else {
        panic!("not ready");
    };
    let start = Instant::now();
    assert_eq!(hold.thaw(), Thawed::Lost);
    assert!(start.elapsed() < Duration::from_millis(1_000));
}

#[test]
fn the_watchdog_that_spoke_first_is_read_even_if_the_unit_has_closed() {
    let (_dir, path, _unit) = unit(vec![Step::Hear, say("ready 1\ndeadline\n"), Step::Close]);
    let Ok(Froze::Ready { hold, .. }) = ask(&path) else {
        panic!("not ready");
    };
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(hold.thaw(), Thawed::Deadline);
}

#[test]
fn a_hold_that_is_dropped_closes_the_connection() {
    let (_dir, path, unit) = unit(vec![Step::Hear, say("ready 1\n")]);
    let Ok(Froze::Ready { hold, .. }) = ask(&path) else {
        panic!("not ready");
    };
    drop(hold);
    assert_eq!(
        unit.join().unwrap(),
        ["freeze 00000000000000ab vg0/vms", "<eof>"]
    );
}

#[test]
fn nothing_to_freeze_leaves_no_hold() {
    let (_dir, path, unit) = unit(vec![Step::Hear, say("nothing\n")]);
    assert!(matches!(ask(&path), Ok(Froze::Nothing)));
    assert_eq!(
        unit.join().unwrap(),
        ["freeze 00000000000000ab vg0/vms", "<eof>"]
    );
}

#[test]
fn every_answer_that_is_not_ready_or_nothing_stops_the_snapshot() {
    let abort = format!("abort {}:agent_unavailable\n", sample_uuid(0));
    let cases = [
        (
            abort.as_str(),
            Stop::Abort(vec![(uuid(0), Why::AgentUnavailable)]),
        ),
        ("busy\n", Stop::Busy),
        ("unavailable\n", Stop::Unavailable),
        ("refused peer\n", Stop::Refused(Refusal::Peer)),
        ("refused volume\n", Stop::Refused(Refusal::Volume)),
        ("refused profile\n", Stop::Refused(Refusal::Profile)),
        ("refused state\n", Stop::Refused(Refusal::State)),
        ("refused command\n", Stop::Refused(Refusal::Command)),
    ];
    for (reply, expected) in cases {
        let (_dir, path, _unit) = unit(vec![Step::Hear, say(reply)]);
        assert_eq!(ask(&path).err(), Some(expected), "{reply:?}");
    }
}

#[test]
fn what_is_not_an_answer_to_a_freeze_is_garbled() {
    let long = format!("{}\n", "a".repeat(MAX_REPLY + 10));
    for reply in [
        "thawed\n",
        "deadline\n",
        "thaw_failed 1\n",
        "ready 0\n",
        "ready\n",
        "hello\n",
        "\n",
        long.as_str(),
    ] {
        let (_dir, path, _unit) = unit(vec![Step::Hear, say(reply)]);
        assert_eq!(
            ask(&path).err(),
            Some(Stop::Garbled),
            "{:?}",
            &reply[..reply.len().min(12)]
        );
    }
    let (_dir, path, _unit) = unit(vec![Step::Hear, Step::Say("\u{ff}\n".to_owned())]);
    assert_eq!(ask(&path).err(), Some(Stop::Garbled));
}

#[test]
fn no_unit_or_one_that_does_not_answer_is_unreachable_in_time() {
    let dir = TempDir::new("cycle-quiesce");
    assert_eq!(ask(&dir.path().join("none")).err(), Some(Stop::Unreachable));

    let (_dir, path, _unit) = unit(vec![Step::Close]);
    assert_eq!(ask(&path).err(), Some(Stop::Unreachable));

    let (_dir, path, _unit) = unit(vec![Step::Hear, Step::Pause(600)]);
    let start = Instant::now();
    assert_eq!(ask(&path).err(), Some(Stop::Unreachable));
    assert!(start.elapsed() >= SHORT && start.elapsed() < Duration::from_millis(1_000));

    let (_dir, path, _unit) = unit(vec![Step::Hear, say("rea"), Step::Pause(600)]);
    assert_eq!(
        ask(&path).err(),
        Some(Stop::Unreachable),
        "half a line is not an answer"
    );
}

#[test]
fn a_unit_that_sends_a_byte_at_a_time_does_not_get_more_time() {
    let steps = std::iter::once(Step::Hear)
        .chain((0..30).flat_map(|_| [say("r"), Step::Pause(20)]))
        .collect();
    let (_dir, path, _unit) = unit(steps);
    let start = Instant::now();
    assert_eq!(ask(&path).err(), Some(Stop::Unreachable));
    assert!(start.elapsed() < Duration::from_millis(1_000));
}

#[test]
fn the_waits_of_the_unit_are_the_ones_derived_in_the_design() {
    assert_eq!(FREEZE_REPLY_WAIT, Duration::from_secs(60));
    assert_eq!(THAW_REPLY_WAIT, Duration::from_secs(60));
    assert_eq!(WRITE_WAIT, Duration::from_secs(2));
}

#[test]
fn what_the_cycle_says_to_the_journal_of_the_system_is_words_and_counts() {
    let abort = Stop::Abort(vec![(uuid(0), Why::Failed), (uuid(1), Why::Missing)]);
    let cases = [
        (abort, "the run stops (2 machines)"),
        (Stop::Busy, "the unit is busy"),
        (Stop::Unavailable, "libvirt does not answer"),
        (Stop::Refused(Refusal::Volume), "the unit refused (volume)"),
        (Stop::Unreachable, "the unit is not there"),
        (Stop::Garbled, "the unit said what it should not"),
    ];
    for (stop, words) in cases {
        assert_eq!(stop.words(), words);
    }
    assert!(
        !Stop::Abort(vec![(uuid(0), Why::Failed)])
            .words()
            .contains(&sample_uuid(0))
    );
}
