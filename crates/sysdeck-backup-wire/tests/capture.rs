#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use sysdeck_backup_snap::{Capture, Copied, CopyFailure, LvmName, Receipt, RunId, Source};
use sysdeck_backup_wire::{CaptureReply, CaptureRequest, Dial, SocketCapture};

fn id() -> String {
    "0123456789abcdef".repeat(4)
}

fn request() -> CaptureRequest {
    CaptureRequest {
        run: RunId::new(0xab),
        source: Source::lvm(
            &LvmName::new("vg0").unwrap(),
            &LvmName::new("home").unwrap(),
        ),
    }
}

#[test]
fn the_request_is_one_strict_line_with_the_run_and_the_volume_only() {
    let line = "capture run=00000000000000ab vg=vg0 lv=home";
    assert_eq!(request().encode(), format!("{line}\n"));
    assert_eq!(CaptureRequest::decode(line).unwrap(), request());
    for bad in [
        "",
        "capture",
        "cycle run=00000000000000ab vg=vg0 lv=home",
        "capture vg=vg0 lv=home run=00000000000000ab",
        "capture run=00000000000000ab vg=vg0",
        "capture run=ab vg=vg0 lv=home",
        "capture run=00000000000000AB vg=vg0 lv=home",
        "capture run=00000000000000ab vg=vg0 lv=home path=/etc",
        "capture run=00000000000000ab vg=vg0 lv=home ",
        "capture  run=00000000000000ab vg=vg0 lv=home",
        "capture run=00000000000000ab vg=-vg0 lv=home",
        "capture run=00000000000000ab vg=vg0 lv=ho/me",
    ] {
        assert!(CaptureRequest::decode(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_reply_is_a_receipt_or_a_word_of_a_closed_list() {
    let receipt = Receipt::new(&id()).unwrap();
    let copied = CaptureReply::Copied(receipt);
    assert_eq!(copied.encode(), format!("OK snapshot={}\n", id()));
    assert_eq!(
        CaptureReply::decode(&format!("OK snapshot={}", id())).unwrap(),
        copied
    );
    for (word, why) in [
        ("failed", CopyFailure::Failed),
        ("incomplete", CopyFailure::Incomplete),
        ("unreadable", CopyFailure::Unreadable),
        ("busy", CopyFailure::Busy),
        ("refused", CopyFailure::Refused),
    ] {
        let reply = CaptureReply::Failed(why);
        assert_eq!(reply.encode(), format!("ERR {word}\n"));
        assert_eq!(CaptureReply::decode(&format!("ERR {word}")).unwrap(), reply);
    }
    assert_eq!(
        CaptureReply::Failed(CopyFailure::Stopped).encode(),
        "ERR failed\n",
        "a stop is the driver's own and is never said"
    );
    let short = format!("OK snapshot={}", &id()[..63]);
    let extra = format!("OK snapshot={} x=1", id());
    let other = format!("OK snap={}", id());
    for bad in [
        "",
        "OK",
        "ERR",
        "ERR ",
        "ERR stopped",
        "ERR  failed",
        "ERR failed ",
        "ERR failed extra",
        short.as_str(),
        extra.as_str(),
        other.as_str(),
        "NO snapshot=x",
    ] {
        assert!(CaptureReply::decode(bad).is_err(), "{bad:?}");
    }
}

/// A dial that hands out one stream, once.
struct Once(Option<UnixStream>);

impl Dial for Once {
    type Stream = UnixStream;
    fn open(&mut self) -> io::Result<UnixStream> {
        self.0.take().ok_or_else(|| io::Error::other("no class"))
    }
}

const TURN: Duration = Duration::from_millis(20);
const LONG: Duration = Duration::from_secs(10);

/// The class's end, which says `reply` after it has read the request, and then what it saw.
fn class_saying(reply: &'static [u8]) -> (Once, thread::JoinHandle<(String, usize)>) {
    let (near, far) = UnixStream::pair().unwrap();
    let class = thread::spawn(move || {
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        let mut far = far;
        while far.read_exact(&mut byte).is_ok() {
            line.push(byte[0]);
            if byte[0] == b'\n' {
                break;
            }
        }
        let _ = far.write_all(reply);
        let mut rest = Vec::new();
        let _ = far.read_to_end(&mut rest);
        (String::from_utf8(line).unwrap(), rest.len())
    });
    (Once(Some(near)), class)
}

fn copy_with(dial: Once, go_on: &mut dyn FnMut() -> bool) -> Result<Copied, CopyFailure> {
    SocketCapture::new(dial, request(), TURN, LONG).copy(std::path::Path::new("/x"), go_on)
}

#[test]
fn the_receipt_reaches_the_driver_and_the_request_is_all_that_was_sent() {
    let reply: &'static [u8] = Box::leak(
        format!("OK snapshot={}\n", id())
            .into_boxed_str()
            .into_boxed_bytes(),
    );
    let (dial, class) = class_saying(reply);
    let got = copy_with(dial, &mut || true).unwrap();
    assert_eq!(got, Copied::Snapshot(Receipt::new(&id()).unwrap()));
    let (said, after) = class.join().unwrap();
    assert_eq!(said, request().encode());
    assert_eq!(
        after, 0,
        "nothing is sent after the request: that is the leash"
    );
}

#[test]
fn each_word_of_the_class_is_the_failure_of_the_copy() {
    for (reply, why) in [
        (&b"ERR incomplete\n"[..], CopyFailure::Incomplete),
        (b"ERR unreadable\n", CopyFailure::Unreadable),
        (b"ERR busy\n", CopyFailure::Busy),
        (b"ERR refused\n", CopyFailure::Refused),
        (b"ERR failed\n", CopyFailure::Failed),
    ] {
        let (dial, class) = class_saying(Box::leak(reply.to_vec().into_boxed_slice()));
        assert_eq!(copy_with(dial, &mut || true), Err(why));
        class.join().unwrap();
    }
}

#[test]
fn a_reply_that_is_not_exactly_one_good_line_is_a_failure() {
    let two = format!("OK snapshot={}\nOK snapshot={}\n", id(), id());
    let long = format!("{}\n", "x".repeat(2000));
    for reply in [
        two.as_bytes(),
        b"hello\n",
        b"\xff\xfe\n",
        long.as_bytes(),
        b"OK snapshot=nothing\n",
    ] {
        let (dial, class) = class_saying(Box::leak(reply.to_vec().into_boxed_slice()));
        assert_eq!(copy_with(dial, &mut || true), Err(CopyFailure::Failed));
        class.join().unwrap();
    }
}

#[test]
fn a_class_that_closes_without_saying_or_cannot_be_reached_is_a_failure() {
    let (near, far) = UnixStream::pair().unwrap();
    drop(far);
    assert_eq!(
        copy_with(Once(Some(near)), &mut || true),
        Err(CopyFailure::Failed)
    );
    assert_eq!(
        copy_with(Once(None), &mut || true),
        Err(CopyFailure::Failed)
    );
}

#[test]
fn the_copy_is_not_begun_when_the_run_says_stop_and_is_given_up_when_it_says_so_later() {
    let mut dialed = Once(None);
    assert_eq!(
        copy_with(std::mem::replace(&mut dialed, Once(None)), &mut || false),
        Err(CopyFailure::Stopped)
    );
    let (near, mut far) = UnixStream::pair().unwrap();
    let mut asked = 0;
    let got = copy_with(Once(Some(near)), &mut || {
        asked += 1;
        asked < 4
    });
    assert_eq!(got, Err(CopyFailure::Stopped));
    assert!(asked >= 4, "it waits in turns and asks between them");
    let mut seen = Vec::new();
    far.read_to_end(&mut seen).unwrap();
    assert_eq!(
        String::from_utf8(seen).unwrap(),
        request().encode(),
        "the connection is closed: that is how the class is told to stop"
    );
}

#[test]
fn a_copy_that_takes_longer_than_the_limit_is_given_up() {
    let (near, _far) = UnixStream::pair().unwrap();
    let mut capture = SocketCapture::new(
        Once(Some(near)),
        request(),
        TURN,
        Duration::from_millis(100),
    );
    let got = capture.copy(std::path::Path::new("/x"), &mut || true);
    assert_eq!(got, Err(CopyFailure::Failed));
}
