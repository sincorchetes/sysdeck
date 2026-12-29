//! The Wayland server of the kiosk: one client, one window that fills the output, and the closed
//! list of globals that the greeter needs (`docs/design/kiosk.md`, "The globals").
//!
//! It stands on `wayland-server` alone (the pure Rust backend that `docs/design/kiosk-audit.md`
//! read), with no toolkit between. What the client sends is validated here, and what is wrong is a
//! protocol error that ends the client: nothing is left to a library that may panic.
//!
//! The pictures of the client are read with `pread` from the file that it gave, never mapped, so
//! a client that cuts the file short gets a protocol error and not a `SIGBUS`, and the kiosk has no
//! `unsafe` of its own for shared memory to answer for.

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

mod compositor;
pub mod damage;
mod globals;
pub mod keymap;
mod output;
mod seat;
mod shm;
#[cfg(test)]
mod tests;
mod xdg;

use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use wayland_protocols::xdg::shell::server::{xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel};
use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use wayland_server::protocol::{
    wl_keyboard::WlKeyboard, wl_output::WlOutput, wl_surface::WlSurface,
};
use wayland_server::{Display, DisplayHandle};

use crate::damage::Rect;

pub use globals::GLOBALS;

/// Where the pictures go: the scanout of a card, or what a test collects.
pub trait Presenter {
    /// Shows `picture` (rows of `stride` bytes, XRGB8888), of which only `damage` changed.
    fn present(&mut self, picture: &[u8], stride: usize, damage: &[Rect]) -> io::Result<()>;
}

/// The size and rate of the one output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// In thousandths of a hertz, as `wl_output` says it.
    pub refresh: u32,
}

/// The most pixels of a side of the output, and of a picture of the client.
pub const MOST_SIDE: u32 = 16_384;

/// What the client was told of its window, and whether it answered.
pub(crate) struct Window {
    pub surface: WlSurface,
    pub shell: XdgSurface,
    pub toplevel: XdgToplevel,
    /// The serial of the last `configure` that was sent, and whether the client answered one.
    pub sent: u32,
    pub acked: bool,
}

/// Everything the handlers of the protocol share.
pub struct State {
    pub(crate) mode: Mode,
    /// The picture that the client made, XRGB8888 with rows of `mode.width * 4` bytes.
    pub(crate) picture: Vec<u8>,
    pub(crate) presenter: Box<dyn Presenter>,
    pub(crate) window: Option<Window>,
    pub(crate) keyboards: Vec<WlKeyboard>,
    /// The outputs that the client holds, to tell them when the mode changes.
    pub(crate) outputs: Vec<WlOutput>,
    pub(crate) keys: seat::Keys,
    pub(crate) serial: u32,
    pub(crate) started: Instant,
    /// Why the server must end, if it was not the client leaving.
    pub failure: Option<String>,
}

/// Knows when the one client is gone.
struct OneClient {
    gone: Arc<AtomicBool>,
}

impl ClientData for OneClient {
    fn initialized(&self, _: ClientId) {}

    fn disconnected(&self, _: ClientId, _: DisconnectReason) {
        self.gone.store(true, Ordering::Release);
    }
}

pub struct Kiosk {
    display: Display<State>,
    state: State,
    gone: Arc<AtomicBool>,
    connected: bool,
}

/// Why the server could not be made.
#[derive(Debug)]
pub enum Refused {
    /// The output is not a size that can be shown.
    Size,
    /// The keymap does not compile.
    Keymap,
    Io(io::Error),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Size => f.write_str("the output is not a size that can be shown"),
            Self::Keymap => f.write_str("the keymap does not compile"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl Kiosk {
    /// A server for an output of `mode`, whose keyboard has the layout of the text `keymap` (the
    /// format that `xkbcommon` writes), and which shows what the client draws through `presenter`.
    pub fn new(mode: Mode, keymap: &str, presenter: Box<dyn Presenter>) -> Result<Self, Refused> {
        let bytes = picture_bytes(mode).ok_or(Refused::Size)?;
        let display = Display::<State>::new()
            .map_err(|error| Refused::Io(io::Error::other(error.to_string())))?;
        globals::create(&display.handle(), mode);
        let keys = seat::Keys::new(keymap)?;
        let state = State {
            mode,
            picture: vec![0; bytes],
            presenter,
            window: None,
            keyboards: Vec::new(),
            outputs: Vec::new(),
            keys,
            serial: 0,
            started: Instant::now(),
            failure: None,
        };
        Ok(Self {
            display,
            state,
            gone: Arc::new(AtomicBool::new(false)),
            connected: false,
        })
    }

    /// Takes the one client, whose end of the socket this is. A second one is refused.
    pub fn connect(&mut self, stream: UnixStream) -> io::Result<()> {
        if self.connected {
            return Err(io::Error::other("the kiosk has one client"));
        }
        let data = Arc::new(OneClient {
            gone: Arc::clone(&self.gone),
        });
        self.display.handle().insert_client(stream, data)?;
        self.connected = true;
        Ok(())
    }

    /// Takes what the client sent, answers, and sends. `Ok(false)` when the kiosk is to end: the
    /// client left, or something failed (`failure`).
    pub fn dispatch(&mut self) -> io::Result<bool> {
        self.display.dispatch_clients(&mut self.state)?;
        self.display.flush_clients()?;
        Ok(!self.ended())
    }

    /// The client was there and is gone, or the server failed.
    pub fn ended(&self) -> bool {
        self.state.failure.is_some() || (self.connected && self.gone.load(Ordering::Acquire))
    }

    pub fn failure(&self) -> Option<&str> {
        self.state.failure.as_deref()
    }

    /// A key of the keyboard of the machine, as the code of evdev. It goes to the window that has the
    /// focus, if there is one.
    pub fn key(&mut self, time: u32, code: u32, pressed: bool) {
        self.state.key(time, code, pressed);
        let _ = self.display.flush_clients();
    }

    /// The screen changed (an output came or went, and the smallest is another): the outputs that the client
    /// holds say the new mode, and the window is told its new size. The picture is made again, black, and the
    /// client draws the whole of it for the size it was told; it is not shown until it does, or until `repaint`.
    /// A mode that is not one that can be shown is refused and nothing changes.
    pub fn resize(&mut self, mode: Mode) -> Result<(), Refused> {
        let bytes = picture_bytes(mode).ok_or(Refused::Size)?;
        let old = self.state.mode;
        if mode == old {
            return Ok(());
        }
        self.state.mode = mode;
        self.state.announce_mode();
        if (mode.width, mode.height) != (old.width, old.height) {
            self.state.picture = vec![0; bytes];
            self.state.configure();
        }
        let _ = self.display.flush_clients();
        Ok(())
    }

    /// The descriptor to wait on for what the client sends: readable when `dispatch` has something to take.
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.display.as_fd()
    }

    /// Shows the whole picture again, for a screen that was given back: the one that was taken away
    /// may have kept nothing.
    pub fn repaint(&mut self) {
        let damage = [Rect::full((self.state.mode.width, self.state.mode.height))];
        let stride = self.state.stride();
        let shown = self
            .state
            .presenter
            .present(&self.state.picture, stride, &damage);
        if let Err(error) = shown {
            self.state
                .fail(format!("the screen could not be shown again: {error}"));
        }
    }

    /// The handle of the display, for what makes a descriptor of the socket of the client.
    pub fn handle(&self) -> DisplayHandle {
        self.display.handle()
    }
}

/// The bytes of a picture of this mode, or `None` if it is not one.
fn picture_bytes(mode: Mode) -> Option<usize> {
    if mode.width == 0 || mode.height == 0 || mode.width > MOST_SIDE || mode.height > MOST_SIDE {
        return None;
    }
    usize::try_from(mode.width)
        .ok()?
        .checked_mul(usize::try_from(mode.height).ok()?)?
        .checked_mul(4)
}

impl State {
    /// Milliseconds since it started, which is what a frame is told.
    pub(crate) fn now(&self) -> u32 {
        u32::try_from(self.started.elapsed().as_millis() & u128::from(u32::MAX)).unwrap_or(0)
    }

    /// A serial for the next event that has one.
    pub(crate) fn next_serial(&mut self) -> u32 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }

    /// The bytes of a row of the picture.
    pub(crate) fn stride(&self) -> usize {
        usize::try_from(self.mode.width)
            .unwrap_or(0)
            .saturating_mul(4)
    }

    /// Ends the server with a reason.
    pub(crate) fn fail(&mut self, reason: String) {
        self.failure.get_or_insert(reason);
    }
}

#[cfg(test)]
impl Kiosk {
    /// How many keyboards the client holds: a test looks at what it let go.
    pub(crate) fn keyboards(&self) -> usize {
        self.state.keyboards.len()
    }
}
