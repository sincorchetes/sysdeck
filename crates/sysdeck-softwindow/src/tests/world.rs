//! The window, its compositor of the test and the program, and what each was told.

use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sysdeck_terminal::host::Size;
use sysdeck_wayland::reexports::wayland_client::Connection;
use sysdeck_wayland::testing::output::{Command, Control, KeyMove, Spec, Told, start};

use crate::app::Client;
use crate::fakes::{Fake, Heard, Shared};
use crate::mode::Mode;

/// A keymap with `a`, Return and the key of Control, which is what the tests press.
pub const KEYMAP: &str = r#"xkb_keymap {
xkb_keycodes "test" {
    minimum = 8;
    maximum = 255;
    <AC01> = 38;
    <RTRN> = 36;
    <UP> = 111;
    <LCTL> = 37;
};
xkb_types "test" {
    virtual_modifiers NumLock;
    type "ONE_LEVEL" {
        modifiers = none;
        map[none] = Level1;
    };
};
xkb_compat "test" {
};
xkb_symbols "test" {
    key <AC01> { type = "ONE_LEVEL", symbols[Group1] = [ a ] };
    key <RTRN> { type = "ONE_LEVEL", symbols[Group1] = [ Return ] };
    key <UP> { type = "ONE_LEVEL", symbols[Group1] = [ Up ] };
    key <LCTL> { type = "ONE_LEVEL", repeat = false, symbols[Group1] = [ Control_L ] };
    modifier_map Control { <LCTL> };
};
};
"#;

/// The keys, as evdev numbers them.
pub const KEY_A: u32 = 30;
pub const KEY_ENTER: u32 = 28;
pub const KEY_UP: u32 = 103;

pub struct World {
    pub client: Client,
    pub control: Control,
    /// Everything the compositor was told, in order.
    pub log: Vec<Told>,
    told: Receiver<Told>,
    /// What the test makes the program write; dropping it ends the program.
    pub program: Option<Sender<Vec<u8>>>,
    pub heard: Arc<Mutex<Heard>>,
    pub fake: Arc<Fake>,
}

impl World {
    pub fn new() -> Self {
        let (socket, control, told) = start(vec![Spec::named("DP-1")]);
        let connection = Connection::from_socket(socket).unwrap();
        let (fake, program, heard) = Fake::new();
        let client = Client::new(
            connection,
            Box::new(Shared(Arc::clone(&fake))),
            Mode::Greeter,
        )
        .unwrap();
        Self {
            client,
            control,
            log: Vec::new(),
            told,
            program: Some(program),
            heard,
            fake,
        }
    }

    /// One turn of the loop, and what the compositor was told in it.
    pub fn turn(&mut self) {
        self.client.step(Duration::from_millis(10)).unwrap();
        self.log.extend(self.told.try_iter());
    }

    /// Turns until `done`, and a failure that shows what was told if it never is.
    pub fn until(&mut self, done: impl Fn(&World) -> bool) {
        for _ in 0..400 {
            self.turn();
            if done(self) {
                return;
            }
        }
        panic!("it did not come: {:#?}", self.log);
    }

    /// Turns enough for what is on its way to arrive, and for what must not come to show that it
    /// did not.
    pub fn settle(&mut self) {
        for _ in 0..25 {
            self.turn();
        }
    }

    pub fn configure(&mut self, size: (u32, u32)) {
        let size = (
            i32::try_from(size.0).unwrap(),
            i32::try_from(size.1).unwrap(),
        );
        self.control
            .send(Command::XdgConfigure(0, size, Vec::new()));
    }

    /// The compositor says that the frame was shown.
    pub fn frame_done(&mut self) {
        self.control.send(Command::FrameDone(0, 16));
    }

    /// How many commits there are in the log.
    pub fn commits(&self) -> usize {
        self.log
            .iter()
            .filter(|told| **told == Told::Committed)
            .count()
    }

    /// The log from `mark` on.
    pub fn since(&self, mark: usize) -> &[Told] {
        self.log.get(mark..).unwrap_or_default()
    }

    /// What the compositor saw in the last buffer that was attached, and the sum of the picture
    /// that the window keeps: they are the same when the buffer shows the picture.
    pub fn last_seen_and_picture(&self) -> (u64, u64) {
        let seen = self.log.iter().rev().find_map(|told| match told {
            Told::Seen(made) => Some(made.sum),
            _ => None,
        });
        let picture = self.client.app.frames.shadow();
        (
            seen.unwrap_or(u64::MAX),
            picture.iter().map(|byte| u64::from(*byte)).sum(),
        )
    }

    /// The sizes that the program was told after it started.
    pub fn resizes(&self) -> Vec<Size> {
        self.heard.lock().unwrap().sizes.clone()
    }

    pub fn written(&self) -> Vec<u8> {
        self.heard.lock().unwrap().written.clone()
    }

    /// What the program was started with.
    pub fn started(&self) -> Vec<Size> {
        self.fake.started.lock().unwrap().clone()
    }

    /// The size of the screen of the program, in cells, that fits `pixels`.
    pub fn cells_for(&self, pixels: (u32, u32)) -> Size {
        let (columns, rows) = self.client.app.soft.fits(pixels);
        Size::clamped(rows, columns)
    }

    /// A keymap and a keyboard on the surface of the window.
    pub fn give_a_keyboard(&mut self) {
        self.control.send(Command::SeatsCan(2));
        self.settle();
        let mut file = KEYMAP.as_bytes().to_vec();
        file.push(0);
        let size = u32::try_from(file.len()).unwrap();
        self.control
            .send(Command::Keyboard(KeyMove::Keymap(file, size, 1)));
        self.control.send(Command::Keyboard(KeyMove::Enter(0)));
        self.settle();
    }

    pub fn press(&mut self, code: u32) {
        self.control
            .send(Command::Keyboard(KeyMove::Key(code, true)));
        self.settle();
    }

    pub fn release(&mut self, code: u32) {
        self.control
            .send(Command::Keyboard(KeyMove::Key(code, false)));
        self.settle();
    }
}
