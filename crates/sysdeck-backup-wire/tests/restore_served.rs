#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod restore_support;

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::thread;

use restore_support::{line, request};
use sysdeck_backup_wire::{
    Progress, RestoreCounts, RestoreFailure, RestoreRequest, Restorer, Served, decode_reply,
    serve_restore,
};

struct Recording(
    Arc<Mutex<Vec<RestoreRequest>>>,
    Result<RestoreCounts, RestoreFailure>,
);

impl Restorer for Recording {
    fn restore(
        &mut self,
        request: &RestoreRequest,
        _: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        self.0.lock().unwrap().push(request.clone());
        self.1
    }
}

fn serve_one(
    text: &[u8],
    answer: Result<RestoreCounts, RestoreFailure>,
) -> (String, Vec<RestoreRequest>, bool) {
    let (mut near, far) = UnixStream::pair().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let class = {
        let mut restorer = Recording(Arc::clone(&seen), answer);
        thread::spawn(move || serve_restore(&far, &mut restorer, || {}).unwrap())
    };
    near.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    near.write_all(text).unwrap();
    let mut said = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(&near), &mut said).unwrap();
    let served = class.join().unwrap();
    let asked = seen.lock().unwrap().clone();
    (said, asked, matches!(served, Served::Done("restore")))
}

#[test]
fn the_class_restores_what_was_asked_and_says_the_counts_and_refuses_the_rest_without_calling_it() {
    let counts = RestoreCounts {
        files: 2,
        bytes: 9,
        ..RestoreCounts::default()
    };
    let (said, asked, done) = serve_one(request().encode().as_bytes(), Ok(counts));
    assert_eq!((asked, done), (vec![request()], true));
    assert_eq!(decode_reply(said.trim_end()).unwrap(), Ok(counts));
    let (said, asked, done) =
        serve_one(request().encode().as_bytes(), Err(RestoreFailure::Changed));
    assert_eq!(
        (decode_reply(said.trim_end()).unwrap(), asked.len(), done),
        (Err(RestoreFailure::Changed), 1, true)
    );
    for bad in [
        &b"restore nonsense\n"[..],
        b"capture run=00000000000000ab vg=a lv=b\n",
        b"\n",
    ] {
        let (said, asked, done) = serve_one(bad, Ok(counts));
        assert_eq!(said, "ERR refused\n", "{bad:?}");
        assert!(asked.is_empty() && !done, "the class is never asked");
    }
}

/// A restorer that waits to be let go, so that the connection can be closed in the middle of it.
struct Waiting(std::sync::mpsc::Receiver<()>);

impl Restorer for Waiting {
    fn restore(
        &mut self,
        _: &RestoreRequest,
        _: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        let _ = self.0.recv();
        Ok(RestoreCounts::default())
    }
}

fn hangups(close_in_the_middle: bool) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut near, far) = UnixStream::pair().unwrap();
    let hung = Arc::new(AtomicBool::new(false));
    let (release, wait) = std::sync::mpsc::channel();
    let class = {
        let hung = Arc::clone(&hung);
        thread::spawn(move || {
            serve_restore(&far, &mut Waiting(wait), move || {
                hung.store(true, Ordering::SeqCst)
            })
            .ok()
        })
    };
    near.write_all(request().encode().as_bytes()).unwrap();
    near.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    if close_in_the_middle {
        near.shutdown(std::net::Shutdown::Both).unwrap();
        for _ in 0..500 {
            if hung.load(Ordering::SeqCst) {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        release.send(()).unwrap();
        class.join().unwrap();
    } else {
        release.send(()).unwrap();
        let mut said = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(&near), &mut said).unwrap();
        class.join().unwrap();
        near.shutdown(std::net::Shutdown::Both).unwrap();
        thread::sleep(std::time::Duration::from_millis(200));
    }
    hung.load(Ordering::SeqCst)
}

#[test]
fn the_end_of_the_connection_in_the_middle_of_a_restore_is_the_other_end_giving_up_and_not_after_it()
 {
    assert!(
        hangups(true),
        "the other end closed while it restored: the process is told"
    );
    assert!(
        !hangups(false),
        "the other end closed after the answer: nobody is told"
    );
}

#[test]
fn a_path_with_spaces_and_other_characters_travels_escaped_and_is_read_back() {
    let odd = RestoreRequest {
        path: "/my docs/a=b/ñ".to_owned(),
        ..request()
    };
    let text = odd.encode();
    assert!(
        text.trim_end().ends_with("path=/my%20docs/a%3Db/%C3%B1"),
        "{text}"
    );
    assert_eq!(RestoreRequest::decode(text.trim_end()).unwrap(), odd);
    let good = line(&request());
    for bad in [
        "path=/a%2fb",
        "path=/a%0Ab",
        "path=/%C3",
        "path=/a/%2E%2E/b",
        "path=/a%20",
    ] {
        let text = good.replacen("path=/home/alice/docs", bad, 1);
        let outcome = RestoreRequest::decode(&text);
        if bad == "path=/a%20" {
            assert!(outcome.is_ok(), "a name that ends with a space is a name");
        } else {
            assert!(outcome.is_err(), "{bad}");
        }
    }
}

/// A class that only restores: it says nothing of the repository, and is asked to.
struct OnlyRestores;

impl Restorer for OnlyRestores {
    fn restore(
        &mut self,
        _: &RestoreRequest,
        _: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        Ok(RestoreCounts::default())
    }
}

#[test]
fn a_class_that_does_not_list_refuses_to_and_does_not_make_up_an_empty_list() {
    for (line, said) in [
        ("snapshots\n".to_owned(), "ERR refused\n"),
        (
            format!("tree snapshot={} path=/\n", "a".repeat(64)),
            "ERR refused\n",
        ),
    ] {
        let (mut near, far) = UnixStream::pair().unwrap();
        near.set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let class = thread::spawn(move || serve_restore(&far, &mut OnlyRestores, || {}).unwrap());
        near.write_all(line.as_bytes()).unwrap();
        let mut got = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(&near), &mut got).unwrap();
        class.join().unwrap();
        assert_eq!(got, said, "{line:?}");
    }
}
