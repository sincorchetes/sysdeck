//! A client that says what it likes: the connection, the globals it binds, and what makes a window.

use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::backend::protocol::ProtocolError;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_output::WlOutput,
    wl_seat::WlSeat,
    wl_shm::{Format, WlShm},
    wl_surface::WlSurface,
};
use wayland_client::{Connection, DispatchError, EventQueue, QueueHandle};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel, xdg_wm_base::XdgWmBase,
};

use super::harness::{Served, serve};
use super::raw::Raw;

pub struct Client {
    pub raw: Raw,
    pub queue: EventQueue<Raw>,
    pub connection: Connection,
    pub served: Served,
    pub compositor: WlCompositor,
    pub shm: WlShm,
    pub base: XdgWmBase,
    pub seat: WlSeat,
}

pub fn connected() -> Client {
    let (socket, served) = serve();
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<Raw>(&connection).unwrap();
    let qh = queue.handle();
    Client {
        compositor: globals.bind(&qh, 6..=6, ()).unwrap(),
        shm: globals.bind(&qh, 1..=1, ()).unwrap(),
        base: globals.bind(&qh, 6..=6, ()).unwrap(),
        seat: globals.bind(&qh, 7..=7, ()).unwrap(),
        raw: Raw::default(),
        queue,
        connection,
        served,
    }
}

/// The window of a client: its surface, and what makes it a window.
pub struct Window {
    pub surface: WlSurface,
    pub shell: XdgSurface,
    pub toplevel: XdgToplevel,
}

pub fn memory(bytes: &[u8]) -> OwnedFd {
    let mut file = std::fs::File::from(memfd_create("probe", MemfdFlags::CLOEXEC).unwrap());
    file.write_all(bytes).unwrap();
    file.into()
}

/// The picture of `width` by `height` pixels where the pixel `(x, y)` is `[x, y, 7, 0]`, rows of
/// `stride` bytes, from `offset` on.
pub fn pattern(offset: usize, width: usize, height: usize, stride: usize) -> Vec<u8> {
    let mut bytes = vec![0; offset + stride * height];
    for y in 0..height {
        for x in 0..width {
            let at = offset + y * stride + x * 4;
            let pixel = [u8::try_from(x).unwrap(), u8::try_from(y).unwrap(), 7, 0];
            bytes[at..at + 4].copy_from_slice(&pixel);
        }
    }
    bytes
}

impl Client {
    /// The output, which says what it is as soon as it is bound.
    pub fn output(&self) -> WlOutput {
        let (globals, _) = registry_queue_init::<Raw>(&self.connection).unwrap();
        globals.bind(&self.qh(), 4..=4, ()).unwrap()
    }

    pub fn qh(&self) -> QueueHandle<Raw> {
        self.queue.handle()
    }

    pub fn roundtrip(&mut self) -> Result<usize, DispatchError> {
        self.queue.roundtrip(&mut self.raw)
    }

    /// What the server said when it ended the client: the roundtrip fails and the error is this.
    pub fn refused(&mut self) -> ProtocolError {
        assert!(self.roundtrip().is_err(), "it was not refused");
        self.connection
            .protocol_error()
            .expect("a protocol error, not just a closed socket")
    }

    /// Whether the error says `words`. When the tests are built with the rest of the workspace,
    /// a crate there turns on `client_system` of wayland-backend, and the client then reads the
    /// error through libwayland, which keeps the code and the object but not the text: then
    /// there is no text to look at, and only the code and the object say which refusal it was.
    pub fn says(error: &ProtocolError, words: &str) -> bool {
        error.message.is_empty() || error.message.contains(words)
    }

    /// A window, committed, and the `configure` that the server answers with.
    pub fn window(&mut self) -> Window {
        let qh = self.qh();
        let surface = self.compositor.create_surface(&qh, ());
        let shell = self.base.get_xdg_surface(&surface, &qh, ());
        let toplevel = shell.get_toplevel(&qh, ());
        surface.commit();
        self.roundtrip().unwrap();
        Window {
            surface,
            shell,
            toplevel,
        }
    }

    /// Answers the `configure`, as the client has to before it shows anything.
    pub fn answer(&mut self, window: &Window) {
        window.shell.ack_configure(self.raw.serial.unwrap());
    }

    /// A pool of `size` bytes whose file has `content`, and a buffer in it.
    pub fn buffer(
        &self,
        content: &[u8],
        size: i32,
        (offset, width, height, stride): (i32, i32, i32, i32),
    ) -> WlBuffer {
        let qh = self.qh();
        let pool = self.shm.create_pool(memory(content).as_fd(), size, &qh, ());
        pool.create_buffer(offset, width, height, stride, Format::Xrgb8888, &qh, ())
    }

    /// Shows `buffer` on the window, all of it.
    pub fn show(&mut self, window: &Window, buffer: &WlBuffer, (width, height): (i32, i32)) {
        window.surface.attach(Some(buffer), 0, 0);
        window.surface.damage_buffer(0, 0, width, height);
        window.surface.commit();
        self.roundtrip().unwrap();
    }
}
