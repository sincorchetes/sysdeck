//! What the compositor has told this program: the screens, what a capture can be made of, and
//! how the last frame ended. Every message is untrusted: names are cut and lists are bounded.

use sysdeck_wayland::delegate_dmabuf;
use sysdeck_wayland::delegate_image_copy_capture;
use sysdeck_wayland::dmabuf::DmabufState;
use sysdeck_wayland::image_copy_capture::{
    Constraints as Said, FrameFailure, ImageCopyCaptureHandler,
};
use sysdeck_wayland::reexports::wayland_client::globals::{GlobalList, GlobalListContents};
use sysdeck_wayland::reexports::wayland_client::protocol::wl_output::{self, WlOutput};
use sysdeck_wayland::reexports::wayland_client::protocol::wl_registry::WlRegistry;
use sysdeck_wayland::reexports::wayland_client::{Connection, Dispatch, QueueHandle};

use super::Screen;
use super::choose::{Offer, keep};
use super::windows::Windows;

const MOST_SCREENS: usize = 16;
const MOST_NAME: usize = 64;

/// How the frame asked for ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    Ready,
    /// The screen is not the size the buffer was made for: it has to be made again.
    Resized,
    Failed(String),
}

struct Known {
    proxy: WlOutput,
    place: Place,
}

/// What a screen says of itself.
#[derive(Debug, Default, PartialEq, Eq)]
struct Place {
    name: String,
    position: (i32, i32),
    size: (i32, i32),
}

impl Place {
    fn apply(&mut self, event: wl_output::Event) {
        match event {
            wl_output::Event::Geometry { x, y, .. } => self.position = (x, y),
            wl_output::Event::Mode { width, height, .. } => self.size = (width, height),
            wl_output::Event::Name { name } => {
                self.name = name.chars().take(MOST_NAME).collect();
            }
            _ => {}
        }
    }

    fn screen(&self) -> Screen {
        Screen {
            name: self.name.clone(),
            position: self.position,
            size: self.size,
        }
    }
}

/// What a session of capture said of the pictures it can give.
#[derive(Default)]
struct Constraints {
    size: (u32, u32),
    device: Option<u64>,
    offers: Vec<Offer>,
    done: bool,
    stopped: bool,
}

#[derive(Default)]
pub struct Seen {
    outputs: Vec<Known>,
    /// The windows the compositor lists, if it does.
    pub(super) windows: Windows,
    /// What makes the buffers of the card: bound once the connection is made.
    pub(super) dmabuf: Option<DmabufState>,
    session: Constraints,
    ended: Option<Ended>,
}

/// The numbers and versions of the screens the compositor announced.
pub fn output_globals(globals: &GlobalList) -> Vec<(u32, u32)> {
    globals.contents().with_list(|list| {
        list.iter()
            .filter(|global| global.interface == "wl_output")
            .take(MOST_SCREENS)
            .map(|global| (global.name, global.version))
            .collect()
    })
}

impl Seen {
    pub fn next_output(&self) -> usize {
        self.outputs.len()
    }

    pub fn add_output(&mut self, proxy: WlOutput) {
        self.outputs.push(Known {
            proxy,
            place: Place::default(),
        });
    }

    pub fn output(&self, index: usize) -> Option<&WlOutput> {
        self.outputs.get(index).map(|known| &known.proxy)
    }

    pub fn screens(&self) -> Vec<Screen> {
        self.outputs
            .iter()
            .map(|known| known.place.screen())
            .collect()
    }

    /// A new session: what the last one said, and how its frame ended, is forgotten.
    pub fn start_session(&mut self) {
        self.session = Constraints::default();
        self.ended = None;
    }

    /// A new frame is asked for: how the one before ended is forgotten.
    pub fn start_frame(&mut self) {
        self.ended = None;
    }

    pub fn constraints_done(&self) -> bool {
        self.session.done
    }

    pub fn session_stopped(&self) -> bool {
        self.session.stopped
    }

    pub fn buffer_size(&self) -> (u32, u32) {
        self.session.size
    }

    pub fn offers(&self) -> &[Offer] {
        &self.session.offers
    }

    pub fn device(&self) -> Option<u64> {
        self.session.device
    }

    pub fn ended(&self) -> Option<Ended> {
        self.ended.clone()
    }

    /// What a session said of the pictures it can give, all of it: it replaces what the last
    /// round said (a new round comes when the screen changes), and it was said at `done`.
    fn said_constraints(&mut self, said: Said) {
        let mut offers = Vec::new();
        for format in said.formats {
            keep(&mut offers, format.code, format.modifiers);
        }
        let stopped = self.session.stopped;
        self.session = Constraints {
            size: said.size,
            device: said.device,
            offers,
            done: true,
            stopped,
        };
    }

    fn said_stopped(&mut self) {
        self.session.stopped = true;
    }

    fn frame_is_ready(&mut self) {
        self.ended = Some(Ended::Ready);
    }

    fn frame_has_failed(&mut self, failure: FrameFailure) {
        self.ended = Some(match failure {
            // What the buffer was made for is not what the screen is now.
            FrameFailure::BufferConstraints => Ended::Resized,
            other => Ended::Failed(format!("{other:?}")),
        });
    }
}

/// There is one session and one frame at a time, so what is told needs no name: the tag is nothing.
impl ImageCopyCaptureHandler for Seen {
    type Tag = ();

    fn constraints(&mut self, _: &(), constraints: Said) {
        self.said_constraints(constraints);
    }

    fn stopped(&mut self, _: &()) {
        self.said_stopped();
    }

    fn frame_ready(&mut self, _: &()) {
        self.frame_is_ready();
    }

    fn frame_failed(&mut self, _: &(), failure: FrameFailure) {
        self.frame_has_failed(failure);
    }
}

delegate_image_copy_capture!(Seen, tag: ());
delegate_dmabuf!(Seen);

impl Dispatch<WlRegistry, GlobalListContents> for Seen {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as sysdeck_wayland::reexports::wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlOutput, usize> for Seen {
    fn event(
        seen: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(known) = seen.outputs.get_mut(*index) {
            known.place.apply(event);
        }
    }
}

#[cfg(test)]
mod tests;
