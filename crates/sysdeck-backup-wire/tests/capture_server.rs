#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use sysdeck_backup_snap::{CopyFailure, LvmName, Receipt, RunId, Source};
use sysdeck_backup_wire::{CaptureRequest, Copier, Reach, Served, serve_capture};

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

struct Recording {
    seen: Option<CaptureRequest>,
    answer: Result<Receipt, CopyFailure>,
    wait: Option<mpsc::Receiver<()>>,
}

impl Copier for Recording {
    fn copy(&mut self, request: &CaptureRequest) -> Result<Receipt, CopyFailure> {
        self.seen = Some(request.clone());
        if let Some(wait) = &self.wait {
            let _ = wait.recv();
        }
        self.answer.clone()
    }

    fn probe(&mut self) -> Result<Reach, CopyFailure> {
        Err(CopyFailure::Failed)
    }
}

fn recording(answer: Result<Receipt, CopyFailure>) -> Recording {
    Recording {
        seen: None,
        answer,
        wait: None,
    }
}

fn ask(text: &[u8]) -> (UnixStream, UnixStream) {
    let (mut client, class) = UnixStream::pair().unwrap();
    client.write_all(text).unwrap();
    (client, class)
}

#[test]
fn the_class_copies_what_was_asked_and_says_the_receipt() {
    let (mut client, class) = ask(request().encode().as_bytes());
    let mut copier = recording(Ok(Receipt::new(&id()).unwrap()));
    let served = serve_capture(&class, &mut copier, || {}).unwrap();
    assert_eq!(served, Served::Done("capture"));
    assert_eq!(copier.seen, Some(request()));
    let said = line_from(&mut client);
    assert_eq!(said, format!("OK snapshot={}\n", id()));
}

#[test]
fn what_is_not_a_request_is_refused_and_nothing_is_copied() {
    for text in [&b"capture run=zz vg=a lv=b\n"[..], b"hello\n", b"capture"] {
        let (mut client, class) = ask(text);
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let mut copier = recording(Err(CopyFailure::Failed));
        let served = serve_capture(&class, &mut copier, || {}).unwrap();
        assert!(matches!(served, Served::Refused(_)), "{text:?}");
        assert_eq!(copier.seen, None);
        drop(class);
        let said = line_from(&mut client);
        assert_eq!(said, "ERR refused\n");
    }
}

#[test]
fn a_failed_copy_is_told_by_its_word() {
    let (mut client, class) = ask(request().encode().as_bytes());
    let mut copier = recording(Err(CopyFailure::Incomplete));
    serve_capture(&class, &mut copier, || {}).unwrap();
    drop(class);
    let said = line_from(&mut client);
    assert_eq!(said, "ERR incomplete\n");
}

#[test]
fn closing_the_connection_during_the_copy_stops_it_and_closing_it_after_does_not() {
    let (client, class) = ask(request().encode().as_bytes());
    let (hung, heard) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let mut copier = Recording {
        wait: Some(wait),
        ..recording(Err(CopyFailure::Failed))
    };
    let served = thread::spawn(move || {
        let _ = serve_capture(&class, &mut copier, move || hung.send(()).unwrap());
    });
    thread::sleep(Duration::from_millis(100));
    assert!(heard.try_recv().is_err(), "nothing was cancelled yet");
    drop(client);
    heard.recv_timeout(Duration::from_secs(5)).unwrap();
    release.send(()).unwrap();
    served.join().unwrap();

    let (mut client, class) = ask(request().encode().as_bytes());
    let (hung, heard) = mpsc::channel::<()>();
    let mut copier = recording(Ok(Receipt::new(&id()).unwrap()));
    serve_capture(&class, &mut copier, move || {
        let _ = hung.send(());
    })
    .unwrap();
    assert!(line_from(&mut client).starts_with("OK snapshot="));
    drop(client);
    thread::sleep(Duration::from_millis(200));
    assert!(
        heard.try_recv().is_err(),
        "a connection closed after the answer is not a cancel"
    );
}

/// One line from the class. The end of the connection is not waited for: the thread that watches
/// it holds a copy of the socket, so closing the class's handle does not close it.
fn line_from(client: &mut UnixStream) -> String {
    let (mut line, mut byte) = (Vec::new(), [0u8; 1]);
    while client.read_exact(&mut byte).is_ok() {
        line.push(byte[0]);
        if byte[0] == b'\n' {
            break;
        }
    }
    String::from_utf8(line).unwrap()
}
