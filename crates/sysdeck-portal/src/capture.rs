//! Seeing the screen through the compositor: `ext-image-copy-capture`, offered only to the
//! connection `sysdeck-wm` gives the portal, into a buffer of the graphics card that is made
//! here, handed over as a `dmabuf` and read once the compositor has drawn into it.

mod choose;
mod gpu;
mod seen;

use std::error::Error;
use std::os::fd::AsFd;

use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::{Connection, EventQueue};
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::{
    ExtImageCopyCaptureManagerV1, Options,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

pub use choose::{ABGR8888, ARGB8888, XBGR8888, XRGB8888};

use choose::{best, device_of};
use gpu::Card;
use seen::{Ended, Seen};

/// What a screen shows once, as the card keeps it.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// The `fourcc` code of the format of each pixel, four bytes.
    pub format: u32,
    pub stride: u32,
    pub pixels: Vec<u8>,
}

/// A screen the compositor has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub name: String,
    pub position: (i32, i32),
    pub size: (i32, i32),
}

pub struct Capturer {
    queue: EventQueue<Seen>,
    seen: Seen,
    copy: ExtImageCopyCaptureManagerV1,
    sources: ExtOutputImageCaptureSourceManagerV1,
    dmabuf: ZwpLinuxDmabufV1,
}

impl Capturer {
    /// Works over the connection the program was started with. There is one: the compositor
    /// gives it once, and the window to choose shares it.
    pub fn connect(connection: &Connection) -> Result<Self, Box<dyn Error>> {
        let (globals, mut queue) = registry_queue_init::<Seen>(connection)?;
        let qh = queue.handle();
        let copy = globals
            .bind::<ExtImageCopyCaptureManagerV1, _, _>(&qh, 1..=1, ())
            .map_err(|_| "the compositor does not let this program see the screen")?;
        let sources = globals.bind(&qh, 1..=1, ())?;
        let dmabuf = globals.bind(&qh, 3..=4, ())?;
        let mut seen = Seen::default();
        for (name, version) in seen::output_globals(&globals) {
            let index = seen.next_output();
            let proxy = globals
                .registry()
                .bind::<WlOutput, _, _>(name, version.min(4), &qh, index);
            seen.add_output(proxy);
        }
        // Their names and sizes arrive after they are bound.
        queue.roundtrip(&mut seen)?;
        Ok(Self {
            queue,
            seen,
            copy,
            sources,
            dmabuf,
        })
    }

    pub fn screens(&self) -> Vec<Screen> {
        self.seen.screens()
    }

    /// One picture of the screen, the way it is now.
    pub fn grab(&mut self, screen: usize) -> Result<Picture, Box<dyn Error>> {
        let qh = self.queue.handle();
        let output = self.seen.output(screen).ok_or("there is no such screen")?;
        let source = self.sources.create_source(output, &qh, ());
        let session = self.copy.create_session(&source, Options::empty(), &qh, ());
        self.seen.start_session();
        while !self.seen.constraints_done() {
            self.queue.blocking_dispatch(&mut self.seen)?;
            if self.seen.session_stopped() {
                return Err("the compositor stopped the capture".into());
            }
        }
        let (width, height) = self.seen.buffer_size();
        let offer = best(self.seen.offers()).ok_or("no format of the screen can be read")?;
        let device = self
            .seen
            .device()
            .and_then(|bytes| device_of(&bytes))
            .ok_or("the compositor did not say which card draws")?;
        let buffer = Card::open(device)?.make(width, height, offer)?;
        let params = self.dmabuf.create_params(&qh, ());
        let (high, low) = (buffer.modifier >> 32, buffer.modifier & 0xffff_ffff);
        params.add(
            buffer.fd.as_fd(),
            0,
            buffer.offset,
            buffer.stride,
            u32::try_from(high)?,
            u32::try_from(low)?,
        );
        let wl_buffer = params.create_immed(
            i32::try_from(width)?,
            i32::try_from(height)?,
            buffer.format,
            Flags::empty(),
            &qh,
            (),
        );
        params.destroy();
        let frame = session.create_frame(&qh, ());
        frame.attach_buffer(&wl_buffer);
        frame.damage_buffer(0, 0, i32::try_from(width)?, i32::try_from(height)?);
        frame.capture();
        let ended = loop {
            self.queue.blocking_dispatch(&mut self.seen)?;
            if let Some(ended) = self.seen.ended() {
                break ended;
            }
        };
        frame.destroy();
        wl_buffer.destroy();
        session.destroy();
        source.destroy();
        self.queue.roundtrip(&mut self.seen)?;
        match ended {
            Ended::Ready => Ok(Picture {
                width,
                height,
                format: buffer.format,
                stride: buffer.stride,
                pixels: buffer.read()?,
            }),
            Ended::Failed(reason) => {
                Err(format!("the compositor gave no picture: {reason}").into())
            }
        }
    }
}
