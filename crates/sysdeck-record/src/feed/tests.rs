use std::io;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use super::*;

const PATIENCE: Duration = Duration::from_millis(300);

/// An input that keeps what it is written.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<u8>>>);

impl Write for Kept {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An input that takes nothing until it is let go, as an encoder that is stuck.
struct Stuck(Receiver<()>);

impl Write for Stuck {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let _ = self.0.recv();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An input that fails, as the pipe of an encoder that died.
struct Broken;

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn what_is_sent_is_written_in_order_and_the_input_is_closed_after_it() {
    let kept = Kept::default();
    let mut feed = Feed::start(kept.clone());
    let mut buffer = Vec::new();
    for picture in [b"one".to_vec(), b"two".to_vec()] {
        buffer = feed.send(picture, PATIENCE).unwrap();
        // Room for the next one: the writer is quick.
        thread::sleep(Duration::from_millis(50));
    }
    assert!(buffer.is_empty());
    feed.finish().join().unwrap();
    assert_eq!(*kept.0.lock().unwrap(), b"onetwo");
}

#[test]
fn an_encoder_that_takes_nothing_is_given_up_after_the_patience_and_never_waited_for() {
    let (release, stuck) = mpsc::channel();
    let mut feed = Feed::start(Stuck(stuck));
    let started = Instant::now();
    let error = loop {
        match feed.send(vec![0; 16], PATIENCE) {
            Ok(_) => assert!(
                started.elapsed() < Duration::from_secs(5),
                "it never gave up"
            ),
            Err(error) => break error,
        }
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(error.to_string(), "the encoder stopped taking pictures");
    assert!(started.elapsed() >= PATIENCE);
    // The writer is let go, so it ends.
    drop(release);
    feed.finish().join().unwrap();
}

#[test]
fn a_picture_the_encoder_has_no_room_for_comes_back_to_be_used_again() {
    let (_release, stuck) = mpsc::channel();
    let mut feed = Feed::start(Stuck(stuck));
    let mut dropped = None;
    for _ in 0..10 {
        let back = feed.send(vec![7; 16], Duration::from_secs(60)).unwrap();
        if !back.is_empty() {
            dropped = Some(back);
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(dropped, Some(vec![7; 16]));
}

#[test]
fn an_encoder_that_is_gone_is_an_error() {
    let mut feed = Feed::start(Broken);
    let started = Instant::now();
    let result = loop {
        match feed.send(vec![0; 16], Duration::from_secs(60)) {
            Ok(_) if started.elapsed() < Duration::from_secs(5) => {
                thread::sleep(Duration::from_millis(10));
            }
            other => break other,
        }
    };
    assert!(result.is_err());
}
