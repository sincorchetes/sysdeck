//! Seeing the screen through the compositor: `ext-image-copy-capture`, offered only to the
//! connections `sysdeck-wm` gives the portal and the recorder, into a buffer of the graphics
//! card that is made here, handed over as a `dmabuf` and read once the compositor has drawn
//! into it.

#![forbid(unsafe_code)]

mod choose;
mod feed;
mod gpu;
mod named;
mod pixels;
mod probe;
mod seen;
mod windows;

use std::error::Error;
use std::sync::atomic::AtomicBool;

use sysdeck_wayland::dmabuf::DmabufState;
use sysdeck_wayland::foreign_toplevel_list::ForeignToplevelListState;
use sysdeck_wayland::image_copy_capture::ImageCopyCaptureState;
use sysdeck_wayland::reexports::wayland_client::globals::registry_queue_init;
use sysdeck_wayland::reexports::wayland_client::protocol::wl_output::WlOutput;
use sysdeck_wayland::reexports::wayland_client::{Connection, EventQueue};

pub use choose::{ABGR8888, ARGB8888, XBGR8888, XRGB8888};

pub use feed::{Feed, Next, Spec};
pub use named::screen_named;
pub use pixels::PixelChannel;
pub use probe::Probe;
pub use windows::Window;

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
    /// The manager of capture and what makes a source of a screen or, if the compositor offers
    /// them, of a window.
    capture: ImageCopyCaptureState,
    /// The list of windows, kept for as long as the capturer lives: dropping it asks the
    /// compositor to stop listing them. None if the compositor lists none.
    _toplevels: Option<ForeignToplevelListState>,
    /// Where the pixels come from for the buffers that cannot be read here, if the compositor
    /// gave a channel for them.
    pixels: Option<PixelChannel>,
}

impl Capturer {
    /// Lets this capturer ask the compositor to read back what it draws, through `channel`.
    pub fn with_pixels(mut self, channel: Option<PixelChannel>) -> Self {
        self.pixels = channel;
        self
    }

    /// Works over the connection the program was started with. There is one: the compositor
    /// gives it once, and the window to choose shares it.
    pub fn connect(connection: &Connection) -> Result<Self, Box<dyn Error>> {
        let (globals, mut queue) = registry_queue_init::<Seen>(connection)?;
        let qh = queue.handle();
        // The windows are a thing more: a compositor that does not list them still gives screens.
        let capture = ImageCopyCaptureState::bind(&globals, &qh)
            .map_err(|_| "the compositor does not let this program see the screen")?;
        let dmabuf = DmabufState::bind(&globals, &qh)
            .map_err(|_| "the compositor does not give buffers of the card (linux-dmabuf)")?;
        let toplevels = ForeignToplevelListState::bind(&globals, &qh).ok();
        let mut seen = Seen::default();
        seen.dmabuf = Some(dmabuf);
        for (name, version) in seen::output_globals(&globals) {
            let index = seen.next_output();
            let proxy = globals
                .registry()
                .bind::<WlOutput, _, _>(name, version.min(4), &qh, index);
            seen.add_output(proxy);
        }
        // Their names and sizes arrive after they are bound.
        queue.roundtrip(&mut seen)?;
        // The windows are told after the list is bound, and their title and identifier after that.
        queue.roundtrip(&mut seen)?;
        Ok(Self {
            queue,
            seen,
            capture,
            _toplevels: toplevels,
            pixels: None,
        })
    }

    pub fn screens(&self) -> Vec<Screen> {
        self.seen.screens()
    }

    /// The windows that are open now, as the compositor lists them: none if it does not.
    pub fn windows(&self) -> Vec<Window> {
        self.seen.windows.open()
    }

    /// One picture of the screen named `name`, the way it is now.
    pub fn grab(&mut self, name: &str) -> Result<Picture, Box<dyn Error>> {
        let never = AtomicBool::new(false);
        let screen = screen_named(&self.screens(), name)?;
        let mut feed = self.open(screen, false, &never)?;
        match feed.next(&never)? {
            Next::Picture(picture) => Ok(picture),
            Next::Resized => Err("the screen changed its size".into()),
            Next::Stopped => Err("the capture was stopped".into()),
        }
    }
}
