#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use sysdeck_backup_snap::{CopyFailure, Receipt};
use sysdeck_backup_wire::{CaptureRequest, Copier, Dial, Reach, Served, probe, serve_capture};

/// A class that answers the probe with what it is told and has no copy to make.
struct Answering(Result<Reach, CopyFailure>);

impl Copier for Answering {
    fn copy(&mut self, _: &CaptureRequest) -> Result<Receipt, CopyFailure> {
        Err(CopyFailure::Failed)
    }

    fn probe(&mut self) -> Result<Reach, CopyFailure> {
        self.0
    }
}

struct Once(Option<UnixStream>);

impl Dial for Once {
    type Stream = UnixStream;
    fn open(&mut self) -> io::Result<UnixStream> {
        self.0.take().ok_or_else(|| io::Error::other("no class"))
    }
}

const WAIT: Duration = Duration::from_secs(5);

/// The client asks, a class with `answer` serves the one connection.
fn asked(answer: Result<Reach, CopyFailure>) -> Result<Reach, CopyFailure> {
    let (near, far) = UnixStream::pair().unwrap();
    let class = thread::spawn(move || {
        let served = serve_capture(&far, &mut Answering(answer), || {}).unwrap();
        assert_eq!(served, Served::Done("probe"));
    });
    let got = probe(&mut Once(Some(near)), WAIT);
    class.join().unwrap();
    got
}

#[test]
fn the_class_says_whether_the_destination_is_there_and_the_client_hears_it() {
    assert_eq!(asked(Ok(Reach::Reachable)), Ok(Reach::Reachable));
    assert_eq!(asked(Ok(Reach::Offline)), Ok(Reach::Offline));
    assert_eq!(asked(Ok(Reach::Wrong)), Ok(Reach::Wrong));
    assert_eq!(asked(Err(CopyFailure::Failed)), Err(CopyFailure::Failed));
    assert_eq!(
        asked(Err(CopyFailure::Busy)),
        Err(CopyFailure::Failed),
        "whatever it was, the probe says that the class could not tell"
    );
}

#[test]
fn the_words_of_the_answer_are_a_closed_list() {
    assert_eq!(Reach::encode(&Ok(Reach::Reachable)), "OK reachable\n");
    assert_eq!(Reach::encode(&Ok(Reach::Offline)), "OK offline\n");
    assert_eq!(Reach::encode(&Ok(Reach::Wrong)), "OK wrong\n");
    assert_eq!(Reach::encode(&Err(CopyFailure::Refused)), "ERR failed\n");
    assert_eq!(Reach::decode("ERR failed"), Ok(Err(CopyFailure::Failed)));
    assert_eq!(Reach::decode("OK offline"), Ok(Ok(Reach::Offline)));
    for bad in [
        "",
        "OK",
        "OK Reachable",
        "OK  offline",
        "OK offline ",
        "OK there",
        "ERR wrong",
        "ERR busy",
        "NO offline",
    ] {
        assert!(Reach::decode(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn only_the_bare_word_is_a_probe() {
    for line in ["probe x\n", "probe \n", "Probe\n", " probe\n", "probes\n"] {
        let (mut client, class) = UnixStream::pair().unwrap();
        client.write_all(line.as_bytes()).unwrap();
        let served = serve_capture(&class, &mut Answering(Ok(Reach::Reachable)), || {}).unwrap();
        assert!(matches!(served, Served::Refused(_)), "{line:?}");
        drop(class);
        let mut said = String::new();
        client.read_to_string(&mut said).unwrap();
        assert_eq!(said, "ERR refused\n", "{line:?}");
    }
}

#[test]
fn a_class_that_is_not_there_or_says_nonsense_is_a_failure() {
    assert_eq!(probe(&mut Once(None), WAIT), Err(CopyFailure::Failed));
    for reply in [
        &b"nonsense\n"[..],
        b"OK reachable",
        b"OK offline\nOK offline\n",
        b"",
    ] {
        let (near, mut far) = UnixStream::pair().unwrap();
        let sent = reply.to_vec();
        let class = thread::spawn(move || {
            let mut asked = [0u8; 6];
            far.read_exact(&mut asked).unwrap();
            assert_eq!(&asked, b"probe\n");
            far.write_all(&sent).unwrap();
        });
        assert_eq!(
            probe(&mut Once(Some(near)), Duration::from_millis(300)),
            Err(CopyFailure::Failed),
            "{reply:?}"
        );
        class.join().unwrap();
    }
}
