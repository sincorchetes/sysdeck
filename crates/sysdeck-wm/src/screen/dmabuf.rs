//! `linux-dmabuf`: programs hand over what they drew on the graphics card without a copy.
//!
//! A buffer is accepted only after the renderer has taken it. The renderer belongs to the
//! screen and the requests arrive at the state, so they wait there until the screen is next.

use std::fs;
use std::mem;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use sysdeck_compositor::backend::allocator::dmabuf::Dmabuf;
use sysdeck_compositor::backend::allocator::format::FormatSet;
use sysdeck_compositor::backend::drm::{DrmNode, DrmSurface, NodeType};
use sysdeck_compositor::backend::egl::EGLDevice;
use sysdeck_compositor::backend::renderer::ImportDma;
use sysdeck_compositor::backend::renderer::gles::GlesRenderer;
use sysdeck_compositor::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1::TrancheFlags;
use sysdeck_compositor::wayland::dmabuf::{
    DmabufFeedback, DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState,
    ImportNotifier,
};

use crate::budget::Thing;
use crate::state::State;

/// The most buffers that can wait to be taken. A turn of the event loop empties the list.
const WAITING: usize = 64;

impl DmabufHandler for State {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        buffer: Dmabuf,
        notifier: ImportNotifier,
    ) {
        if self.imports.len() >= WAITING {
            notifier.failed();
            return;
        }
        self.imports.push((buffer, notifier));
    }
}

/// Announces the protocol with the formats of the card that draws the screen. Without a device
/// to name, programs are told the formats alone (version 3).
pub fn offer(renderer: &GlesRenderer, state: &mut State) {
    let formats = renderer.dmabuf_formats();
    let device = render_node(renderer).and_then(|path| fs::metadata(path).ok());
    let feedback = device.and_then(|node| {
        DmabufFeedbackBuilder::new(node.rdev(), formats.clone())
            .build()
            .ok()
    });
    match feedback {
        Some(feedback) => {
            state
                .dmabuf
                .create_global_with_default_feedback::<State>(&state.display, &feedback);
        }
        None => {
            eprintln!("sysdeck-wm: no render device found: linux-dmabuf without feedback");
            state.dmabuf.create_global::<State>(&state.display, formats);
        }
    }
}

/// What a program is told about the buffers to make for one monitor: the formats to draw with
/// and, for a program shown as it is on a plane, those the planes take, so the picture reaches
/// the monitor with no drawing by us.
pub struct SurfaceFeedback {
    pub render: DmabufFeedback,
    pub scanout: DmabufFeedback,
}

/// The feedback of a monitor, from the formats of the renderer and those its planes take. The
/// planes' formats are cut to those we can draw, so a picture the planes refuse still has a
/// way to the screen.
pub fn surface_feedback(
    card: DrmNode,
    surface: &DrmSurface,
    render_formats: &FormatSet,
) -> Option<SurfaceFeedback> {
    let render_node = card.node_with_type(NodeType::Render).and_then(Result::ok);
    let render_device = render_node.unwrap_or(card).dev_id();
    let scanout_device = surface.device_fd().dev_id().ok()?;
    let planes = surface.planes();
    let planes_formats: FormatSet = surface
        .plane_info()
        .formats
        .iter()
        .copied()
        .chain(
            planes
                .overlay
                .iter()
                .flat_map(|plane| plane.formats.iter().copied()),
        )
        .collect::<FormatSet>()
        .intersection(render_formats)
        .copied()
        .collect();
    let builder = || DmabufFeedbackBuilder::new(render_device, render_formats.iter().copied());
    let render = builder().build().ok()?;
    let scanout = builder()
        .add_preference_tranche(
            scanout_device,
            TrancheFlags::Scanout,
            planes_formats,
            4u32..=6,
        )
        .build()
        .ok()?;
    Some(SurfaceFeedback { render, scanout })
}

/// The render device of the card that draws the screen.
pub fn render_node(renderer: &GlesRenderer) -> Option<PathBuf> {
    let device = EGLDevice::device_for_display(renderer.egl_context().display()).ok()?;
    device.render_device_path().ok()
}

pub fn take_buffers(renderer: &mut GlesRenderer, state: &mut State) {
    for (buffer, notifier) in mem::take(&mut state.imports) {
        match renderer.import_dmabuf(&buffer, None) {
            Ok(_) => {
                // The error means the program is gone: there is nobody to tell.
                if let Ok(buffer) = notifier.successful::<State>() {
                    state.count_for(&buffer, Thing::Buffer);
                }
            }
            Err(error) => {
                eprintln!("sysdeck-wm: a buffer of a program was refused: {error}");
                notifier.failed();
            }
        }
    }
}
