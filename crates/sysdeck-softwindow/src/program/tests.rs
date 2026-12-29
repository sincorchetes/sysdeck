use std::sync::Arc;
use std::time::Duration;

use sysdeck_wayland::reexports::calloop::EventLoop;
use sysdeck_wayland::reexports::calloop::channel::Event;

use super::*;
use crate::fakes::{Fails, Fake, Shared};

fn collect(program: Program) -> (Vec<Vec<u8>>, bool) {
    let mut events: EventLoop<'static, (Vec<Vec<u8>>, bool)> = EventLoop::try_new().unwrap();
    events
        .handle()
        .insert_source(program.output, |event, (), (got, closed)| match event {
            Event::Msg(Output::Chunk(bytes)) => got.push(bytes),
            Event::Msg(Output::Ended) | Event::Closed => *closed = true,
        })
        .unwrap();
    let mut state = (Vec::new(), false);
    for _ in 0..200 {
        events
            .dispatch(Duration::from_millis(20), &mut state)
            .unwrap();
        if state.1 {
            break;
        }
    }
    state
}

#[test]
fn what_the_program_writes_comes_to_the_loop_and_the_end_closes_the_channel() {
    let (fake, send, _) = Fake::new();
    let program = start(&Shared(Arc::clone(&fake)), Size::clamped(24, 80)).unwrap();
    assert_eq!(*fake.started.lock().unwrap(), [Size::clamped(24, 80)]);
    send.send(b"hello".to_vec()).unwrap();
    drop(send);
    let (got, closed) = collect(program);
    assert_eq!(got.concat(), b"hello");
    assert!(closed);
}

#[test]
fn the_end_of_a_program_that_wrote_nothing_more_is_told_without_a_message_after_it() {
    // The loop is woken by the end itself, not by a sender that is dropped.
    let (fake, send, _) = Fake::new();
    let program = start(&Shared(fake), Size::DEFAULT).unwrap();
    send.send(b"last".to_vec()).unwrap();
    let mut events: EventLoop<'static, Vec<Output>> = EventLoop::try_new().unwrap();
    events
        .handle()
        .insert_source(program.output, |event, (), got| {
            if let Event::Msg(output) = event {
                got.push(output);
            }
        })
        .unwrap();
    let mut got = Vec::new();
    for _ in 0..20 {
        events
            .dispatch(Duration::from_millis(10), &mut got)
            .unwrap();
    }
    assert_eq!(got, [Output::Chunk(b"last".to_vec())]);
    // Only now does the program end.
    drop(send);
    for _ in 0..50 {
        events
            .dispatch(Duration::from_millis(10), &mut got)
            .unwrap();
        if got.len() == 2 {
            break;
        }
    }
    assert_eq!(got, [Output::Chunk(b"last".to_vec()), Output::Ended]);
}

/// A program whose output panics when it is read, after it gave something.
struct Panics(bool);

impl Read for Panics {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if std::mem::replace(&mut self.0, true) {
            panic!("the reader of the output fails");
        }
        into[..2].copy_from_slice(b"hi");
        Ok(2)
    }
}

struct Panicking;

impl Spawner for Panicking {
    fn spawn(
        &self,
        _: Size,
        _: Option<&std::path::Path>,
    ) -> io::Result<sysdeck_terminal::host::Spawned> {
        Ok(sysdeck_terminal::host::Spawned {
            session: Box::new(crate::fakes::Typed(Default::default())),
            output: Box::new(Panics(false)),
        })
    }
}

#[test]
fn the_bounds_are_the_ones_the_design_says() {
    assert_eq!((QUEUE, CHUNK), (32, 8192));
}

#[test]
fn a_reader_that_panics_still_ends_the_program_for_the_window() {
    let program = start(&Panicking, Size::DEFAULT).unwrap();
    let (got, closed) = collect(program);
    assert_eq!(got.concat(), b"hi");
    assert!(closed, "the window is told, and does not wait for ever");
}

#[test]
fn a_reader_that_fails_to_read_ends_the_program_too() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("the terminal is gone"))
        }
    }
    let (to, from) = sync_channel(QUEUE);
    pump(Box::new(Broken), to);
    let mut events: EventLoop<'static, Vec<Output>> = EventLoop::try_new().unwrap();
    events
        .handle()
        .insert_source(from, |event, (), got| {
            if let Event::Msg(output) = event {
                got.push(output);
            }
        })
        .unwrap();
    let mut got = Vec::new();
    events
        .dispatch(Duration::from_millis(50), &mut got)
        .unwrap();
    assert_eq!(got, [Output::Ended]);
}

#[test]
fn a_window_that_is_gone_is_not_told_and_the_reader_leaves_in_silence() {
    let (to, from) = sync_channel(QUEUE);
    drop(from);
    let (send, feed) = std::sync::mpsc::channel();
    send.send(b"x".to_vec()).unwrap();
    pump(
        Box::new(crate::fakes::Fed {
            from: feed,
            left: Vec::new(),
        }),
        to,
    );
}

#[test]
fn a_chunk_is_never_more_than_the_size_of_one() {
    let (fake, send, _) = Fake::new();
    let program = start(&Shared(fake), Size::DEFAULT).unwrap();
    send.send(vec![7; CHUNK * 3]).unwrap();
    drop(send);
    let (got, _) = collect(program);
    assert!(got.iter().all(|chunk| chunk.len() <= CHUNK));
    assert_eq!(got.concat(), vec![7; CHUNK * 3]);
}

#[test]
fn a_program_that_cannot_start_says_why() {
    let error = start(&Fails, Size::DEFAULT).err().unwrap();
    assert!(error.to_string().contains("no such program"));
}
