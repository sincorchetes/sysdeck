//! What the compositor has told this program: the screens, what a capture can be made of, and
//! how the last frame ended. Every message is untrusted: names are cut and lists are bounded.

use sysdeck_client_toolkit::delegate_image_copy_capture;
use sysdeck_client_toolkit::image_copy_capture::ImageCopyCaptureHandler;
use sysdeck_client_toolkit::reexports::client::globals::{GlobalList, GlobalListContents};
use sysdeck_client_toolkit::reexports::client::protocol::wl_buffer::WlBuffer;
use sysdeck_client_toolkit::reexports::client::protocol::wl_output::{self, WlOutput};
use sysdeck_client_toolkit::reexports::client::protocol::wl_registry::WlRegistry;
use sysdeck_client_toolkit::reexports::client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
};
use sysdeck_client_toolkit::reexports::protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    ExtImageCopyCaptureFrameV1, FailureReason,
};
use sysdeck_client_toolkit::reexports::protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1;
use sysdeck_client_toolkit::reexports::protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1;
use sysdeck_client_toolkit::reexports::protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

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

    /// The session said the size of the buffer it wants.
    fn said_size(&mut self, width: u32, height: u32) {
        let session = &mut self.session;
        // A new batch of what is allowed replaces the one before.
        if session.done {
            *session = Constraints::default();
        }
        session.size = (width, height);
    }

    fn said_device(&mut self, device: Option<u64>) {
        self.session.device = device;
    }

    fn said_format(&mut self, format: u32, modifiers: Vec<u64>) {
        keep(&mut self.session.offers, format, modifiers);
    }

    fn said_done(&mut self) {
        self.session.done = true;
    }

    fn said_stopped(&mut self) {
        self.session.stopped = true;
    }

    fn frame_is_ready(&mut self) {
        self.ended = Some(Ended::Ready);
    }

    fn frame_has_failed(&mut self, reason: WEnum<FailureReason>) {
        self.ended = Some(match reason {
            // What the buffer was made for is not what the screen is now.
            WEnum::Value(FailureReason::BufferConstraints) => Ended::Resized,
            other => Ended::Failed(format!("{other:?}")),
        });
    }
}

impl ImageCopyCaptureHandler for Seen {
    fn buffer_size(&mut self, _: &ExtImageCopyCaptureSessionV1, width: u32, height: u32) {
        self.said_size(width, height);
    }

    fn dmabuf_device(&mut self, _: &ExtImageCopyCaptureSessionV1, device: Option<u64>) {
        self.said_device(device);
    }

    fn dmabuf_format(
        &mut self,
        _: &ExtImageCopyCaptureSessionV1,
        format: u32,
        modifiers: Vec<u64>,
    ) {
        self.said_format(format, modifiers);
    }

    fn session_done(&mut self, _: &ExtImageCopyCaptureSessionV1) {
        self.said_done();
    }

    fn session_stopped(&mut self, _: &ExtImageCopyCaptureSessionV1) {
        self.said_stopped();
    }

    fn frame_ready(&mut self, _: &ExtImageCopyCaptureFrameV1) {
        self.frame_is_ready();
    }

    fn frame_failed(&mut self, _: &ExtImageCopyCaptureFrameV1, reason: WEnum<FailureReason>) {
        self.frame_has_failed(reason);
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Seen {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as sysdeck_client_toolkit::reexports::client::Proxy>::Event,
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

delegate_image_copy_capture!(Seen);
delegate_noop!(Seen: ignore ZwpLinuxDmabufV1);
delegate_noop!(Seen: ignore ZwpLinuxBufferParamsV1);
delegate_noop!(Seen: ignore WlBuffer);

#[cfg(test)]
mod tests;
