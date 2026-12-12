//! Seeing the screen through the compositor: `ext-image-copy-capture`, offered only to the
//! connections `sysdeck-wm` gives the portal and the recorder, into a buffer of the graphics
//! card that is made here, handed over as a `dmabuf` and read once the compositor has drawn
//! into it.

#![forbid(unsafe_code)]

mod choose;
mod feed;
mod gpu;
mod seen;

use std::error::Error;
use std::sync::atomic::AtomicBool;

use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::{Connection, EventQueue};
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

pub use choose::{ABGR8888, ARGB8888, XBGR8888, XRGB8888};

pub use feed::{Feed, Next, Spec};

use seen::Seen;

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
        let never = AtomicBool::new(false);
        let mut feed = self.open(screen, false, &never)?;
        match feed.next(&never)? {
            Next::Picture(picture) => Ok(picture),
            Next::Resized => Err("the screen changed its size".into()),
            Next::Stopped => Err("the capture was stopped".into()),
        }
    }
}
