//! A server in a thread, with a presenter that keeps what it was shown, and the end of the socket
//! for the client.

use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::damage::Rect;
use crate::{Kiosk, Mode, Presenter};

/// What the presenter was shown.
#[derive(Default)]
pub struct Shown {
    /// The last picture, XRGB8888 rows of `stride` bytes.
    pub picture: Vec<u8>,
    pub stride: usize,
    /// The damage of each picture, in order.
    pub damage: Vec<Vec<Rect>>,
}

pub struct Collect(pub Arc<Mutex<Shown>>);

impl Presenter for Collect {
    fn present(&mut self, picture: &[u8], stride: usize, damage: &[Rect]) -> std::io::Result<()> {
        let mut shown = self.0.lock().unwrap();
        shown.picture = picture.to_vec();
        shown.stride = stride;
        shown.damage.push(damage.to_vec());
        Ok(())
    }
}

pub enum Order {
    Key(u32, bool),
    /// The console goes, and comes back.
    Blur,
    Focus,
    /// The screen changes: what the server answers is told on the channel (`false` if it was refused).
    Resize(Mode, Sender<bool>),
    /// How many keyboards the server holds, told on this channel.
    Keyboards(Sender<usize>),
    Stop,
}

pub const MODE: Mode = Mode {
    width: 800,
    height: 400,
    refresh: 60_000,
};

/// A keymap with `a` and the key of Control, which is what the tests press.
pub const KEYMAP: &str = r#"xkb_keymap {
xkb_keycodes "test" {
    minimum = 8;
    maximum = 255;
    <AC01> = 38;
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
    interpret Control_L { action = SetMods(modifiers = Control); };
};
xkb_symbols "test" {
    key <AC01> { type = "ONE_LEVEL", symbols[Group1] = [ a ] };
    key <LCTL> { type = "ONE_LEVEL", repeat = false, symbols[Group1] = [ Control_L ] };
    modifier_map Control { <LCTL> };
};
};
"#;

pub struct Served {
    orders: Sender<Order>,
    pub shown: Arc<Mutex<Shown>>,
    thread: Option<JoinHandle<Result<(), String>>>,
}

/// A server for `MODE`, and the end of the socket that is the client's.
pub fn serve() -> (UnixStream, Served) {
    let (client, theirs) = UnixStream::pair().unwrap();
    let shown = Arc::new(Mutex::new(Shown::default()));
    let (orders, received): (Sender<Order>, Receiver<Order>) = channel();
    let presenter = Collect(Arc::clone(&shown));
    let thread = std::thread::spawn(move || {
        let mut kiosk = Kiosk::new(MODE, KEYMAP, Box::new(presenter)).map_err(|e| e.to_string())?;
        kiosk.connect(theirs).map_err(|e| e.to_string())?;
        // A server that does not answer must fail the test and not hang it: after a while it ends, which
        // closes the socket, and the client that was waiting on it gets an error.
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            if Instant::now() > deadline {
                return Err("the server ran for too long".to_owned());
            }
            while let Ok(order) = received.try_recv() {
                match order {
                    Order::Key(code, pressed) => kiosk.key(1, code, pressed),
                    Order::Blur => kiosk.blur_keyboard(),
                    Order::Focus => kiosk.focus_keyboard(),
                    Order::Resize(mode, answer) => {
                        let _ = answer.send(kiosk.resize(mode).is_ok());
                    }
                    Order::Keyboards(answer) => {
                        let _ = answer.send(kiosk.keyboards());
                    }
                    Order::Stop => return Ok(()),
                }
            }
            if !kiosk.dispatch().map_err(|e| e.to_string())? {
                return kiosk
                    .failure()
                    .map_or(Ok(()), |reason| Err(reason.to_owned()));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    (
        client,
        Served {
            orders,
            shown,
            thread: Some(thread),
        },
    )
}

impl Served {
    pub fn key(&self, code: u32, pressed: bool) {
        self.orders.send(Order::Key(code, pressed)).unwrap();
    }

    /// How many pictures were shown.
    pub fn pictures(&self) -> usize {
        self.shown.lock().unwrap().damage.len()
    }

    /// The server ended by itself (the client left or failed): what it said. If it is still
    /// running after a while, it is stopped, and that is an error.
    pub fn ended(&mut self) -> Result<(), String> {
        let thread = self.thread.take().unwrap();
        for _ in 0..500 {
            if thread.is_finished() {
                return thread.join().unwrap();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.orders.send(Order::Stop);
        let _ = thread.join();
        Err("the server was still running".to_owned())
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Served {
    /// How many keyboards the server holds right now.
    pub fn keyboards(&self) -> usize {
        let (answer, heard) = channel();
        self.orders.send(Order::Keyboards(answer)).unwrap();
        heard.recv_timeout(Duration::from_secs(2)).unwrap()
    }
}

impl Served {
    /// The screen changes to `mode`. Whether the server took it.
    pub fn resize(&self, mode: Mode) -> bool {
        let (answer, heard) = channel();
        self.orders.send(Order::Resize(mode, answer)).unwrap();
        heard.recv_timeout(Duration::from_secs(2)).unwrap()
    }
}

impl Served {
    /// The console goes to another.
    pub fn blur(&self) {
        self.orders.send(Order::Blur).unwrap();
    }

    /// The console is back.
    pub fn focus(&self) {
        self.orders.send(Order::Focus).unwrap();
    }
}
