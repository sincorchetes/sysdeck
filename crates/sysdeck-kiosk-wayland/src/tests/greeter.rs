//! The real window of the greeter that draws with the CPU, against the real server.

use std::io::{self, Read};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sysdeck_softwindow::app::Client;
use sysdeck_softwindow::mode::Mode;
use sysdeck_terminal::host::{Session, Size, Spawned, Spawner};
use wayland_client::Connection;

use super::harness::{MODE, Served, serve};
use crate::damage::Rect;

/// What the program in the window was told: what was typed to it and the sizes it was started with.
#[derive(Default)]
struct Heard {
    written: Vec<u8>,
    started: Vec<Size>,
}

struct Typed(Arc<Mutex<Heard>>);

impl Session for Typed {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.lock().unwrap().written.extend_from_slice(bytes);
        Ok(())
    }

    fn resize(&mut self, _: Size) -> io::Result<()> {
        Ok(())
    }
}

/// What the program writes, which the test gives.
struct Fed {
    from: Receiver<Vec<u8>>,
    left: Vec<u8>,
}

impl Read for Fed {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.left.is_empty() {
            let Ok(bytes) = self.from.recv() else {
                return Ok(0);
            };
            self.left = bytes;
        }
        let taken = self.left.len().min(into.len());
        into[..taken].copy_from_slice(&self.left[..taken]);
        self.left.drain(..taken);
        Ok(taken)
    }
}

struct Program {
    heard: Arc<Mutex<Heard>>,
    feed: Mutex<Option<Receiver<Vec<u8>>>>,
}

/// The program, shared with the test that looks at what it heard.
struct Shared(Arc<Program>);

impl Spawner for Shared {
    fn spawn(&self, size: Size, _: Option<&std::path::Path>) -> io::Result<Spawned> {
        let program = &self.0;
        program.heard.lock().unwrap().started.push(size);
        let from = program.feed.lock().unwrap().take().unwrap();
        Ok(Spawned {
            session: Box::new(Typed(Arc::clone(&program.heard))),
            output: Box::new(Fed {
                from,
                left: Vec::new(),
            }),
        })
    }
}

struct Screen {
    client: Client,
    served: Served,
    /// What the test makes the program write; dropping it ends the program.
    program: Option<Sender<Vec<u8>>>,
    heard: Arc<Mutex<Heard>>,
}

fn screen() -> Screen {
    let (socket, served) = serve();
    let (send, feed) = channel();
    let heard = Arc::new(Mutex::new(Heard::default()));
    let program = Arc::new(Program {
        heard: Arc::clone(&heard),
        feed: Mutex::new(Some(feed)),
    });
    let connection = Connection::from_socket(socket).unwrap();
    let client = Client::new(connection, Box::new(Shared(program)), Mode::Greeter).unwrap();
    Screen {
        client,
        served,
        program: Some(send),
        heard,
    }
}

impl Screen {
    /// Turns the loop of the window until `done`.
    fn until(&mut self, done: impl Fn(&Screen) -> bool) {
        for _ in 0..600 {
            self.client.step(Duration::from_millis(5)).unwrap();
            if done(self) {
                return;
            }
        }
        panic!("it did not come: {} pictures", self.served.pictures());
    }

    fn write(&self, bytes: &[u8]) {
        self.program.as_ref().unwrap().send(bytes.to_vec()).unwrap();
    }

    fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let shown = self.served.shown.lock().unwrap();
        let at = y * shown.stride + x * 4;
        [
            shown.picture[at],
            shown.picture[at + 1],
            shown.picture[at + 2],
        ]
    }

    fn damage(&self, picture: usize) -> Vec<Rect> {
        self.served.shown.lock().unwrap().damage[picture].clone()
    }
}

/// The background of the grid, 1e1e2e, as the blue, green and red that a picture holds.
const BACKGROUND: [u8; 3] = [0x2e, 0x1e, 0x1e];
/// The red of the palette, f38ba8.
const RED: [u8; 3] = [0xa8, 0x8b, 0xf3];

#[test]
fn the_window_is_configured_to_the_output_and_its_first_picture_is_all_of_it() {
    let mut screen = screen();
    screen.until(|s| s.served.pictures() >= 1);
    assert_eq!(screen.damage(0), [Rect::full((MODE.width, MODE.height))]);
    assert_eq!(screen.pixel(0, 0), BACKGROUND);
    assert_eq!(
        screen.pixel(MODE.width as usize - 1, MODE.height as usize - 1),
        BACKGROUND,
        "the strip that the cells do not reach is the background too"
    );
    assert_eq!(screen.heard.lock().unwrap().started.len(), 1);
}

#[test]
fn what_the_program_writes_is_shown_where_it_is_and_only_there() {
    let mut screen = screen();
    screen.until(|s| s.served.pictures() >= 1);
    screen.write(b"\x1b[41m  \x1b[0m");
    screen.until(|s| s.served.pictures() >= 2);
    let damage = screen.damage(1);
    assert_eq!(damage.len(), 1);
    let rect = damage[0];
    assert_eq!((rect.x, rect.y, rect.w), (0, 0, MODE.width));
    assert!(rect.h < MODE.height, "a row and not the screen: {rect:?}");
    assert_eq!(screen.pixel(2, 2), RED);
    assert_eq!(
        screen.pixel(MODE.width as usize - 1, MODE.height as usize - 1),
        BACKGROUND
    );
}

#[test]
fn a_key_of_the_machine_reaches_the_program_through_the_window() {
    let mut screen = screen();
    screen.until(|s| s.served.pictures() >= 1);
    // The keyboard is asked for when the seat says it has one: give it a few turns.
    for _ in 0..40 {
        screen.client.step(Duration::from_millis(5)).unwrap();
    }
    screen.served.key(30, true);
    screen.served.key(30, false);
    screen.until(|s| s.heard.lock().unwrap().written == b"a");
}

#[test]
fn when_the_program_ends_the_window_and_then_the_server_end() {
    let mut screen = screen();
    screen.until(|s| s.served.pictures() >= 1);
    drop(screen.program.take());
    screen.until(|s| s.client.app.ended);
    let Screen {
        client, mut served, ..
    } = screen;
    drop(client);
    assert_eq!(served.ended(), Ok(()));
}
