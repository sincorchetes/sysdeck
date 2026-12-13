//! What the compositor has told this program: the screens, what a capture can be made of, and
//! how the last frame ended. Every message is untrusted: names are cut and lists are bounded.

use wayland_client::globals::{GlobalList, GlobalListContents};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    self, ExtImageCopyCaptureFrameV1, FailureReason,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::{
    self, ExtImageCopyCaptureSessionV1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

use super::Screen;
use super::choose::{Offer, keep, modifiers_of};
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
    device: Option<Vec<u8>>,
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

    pub fn device(&self) -> Option<Vec<u8>> {
        self.session.device.clone()
    }

    pub fn ended(&self) -> Option<Ended> {
        self.ended.clone()
    }

    /// What a session of capture said.
    fn session_event(&mut self, event: ext_image_copy_capture_session_v1::Event) {
        let session = &mut self.session;
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                // A new batch of what is allowed replaces the one before.
                if session.done {
                    *session = Constraints::default();
                }
                session.size = (width, height);
            }
            ext_image_copy_capture_session_v1::Event::DmabufDevice { device } => {
                session.device = Some(device);
            }
            ext_image_copy_capture_session_v1::Event::DmabufFormat { format, modifiers } => {
                keep(&mut session.offers, format, modifiers_of(&modifiers));
            }
            ext_image_copy_capture_session_v1::Event::Done => session.done = true,
            ext_image_copy_capture_session_v1::Event::Stopped => session.stopped = true,
            _ => {}
        }
    }

    /// How the frame asked for ended.
    fn frame_event(&mut self, event: ext_image_copy_capture_frame_v1::Event) {
        match event {
            ext_image_copy_capture_frame_v1::Event::Ready => self.ended = Some(Ended::Ready),
            ext_image_copy_capture_frame_v1::Event::Failed { reason } => {
                self.ended = Some(match reason {
                    // What the buffer was made for is not what the screen is now.
                    WEnum::Value(FailureReason::BufferConstraints) => Ended::Resized,
                    other => Ended::Failed(format!("{other:?}")),
                });
            }
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Seen {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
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

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Seen {
    fn event(
        seen: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        seen.session_event(event);
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Seen {
    fn event(
        seen: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        seen.frame_event(event);
    }
}

delegate_noop!(Seen: ignore ExtImageCopyCaptureManagerV1);
delegate_noop!(Seen: ignore ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Seen: ignore ExtImageCaptureSourceV1);
delegate_noop!(Seen: ignore ZwpLinuxDmabufV1);
delegate_noop!(Seen: ignore ZwpLinuxBufferParamsV1);
delegate_noop!(Seen: ignore ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Seen: ignore WlBuffer);

#[cfg(test)]
mod tests;
