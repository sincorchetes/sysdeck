//! One monitor: the connector it is plugged into, what drives it and the frame on its way.

use std::error::Error;
use std::time::Instant;

use smithay::backend::allocator::gbm::GbmAllocator;
use smithay::backend::drm::DrmDeviceFd;
use smithay::backend::drm::compositor::{DrmCompositor, FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::GbmFramebufferExporter;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::output::Output;
use smithay::reexports::drm::control::{Mode, connector, crtc};
use smithay::reexports::wayland_server::backend::GlobalId;

use super::super::cursor::Cursor;
use super::super::dmabuf::SurfaceFeedback;
use super::super::{Painter, background};
use crate::state::State;

pub type Compositor = DrmCompositor<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    OutputPresentationFeedback,
    DrmDeviceFd,
>;

/// A frame handed to the kernel and not yet on the monitor.
pub struct Queued {
    /// Whether it was drawn locked, so the locker can be told once it is seen.
    pub locked: bool,
}

pub struct Monitor {
    pub connector: connector::Handle,
    pub crtc: crtc::Handle,
    pub mode: Mode,
    pub output: Output,
    /// What announces it to the clients.
    pub global: GlobalId,
    pub compositor: Compositor,
    /// What programs are told of the buffers to make for it; none if the planes said nothing.
    pub feedback: Option<SurfaceFeedback>,
    pub queued: Option<Queued>,
    /// Something changed since it was last drawn.
    pub dirty: bool,
    /// A timer will ask for frames: there is no vblank to do it.
    pub waiting: bool,
}

impl Monitor {
    /// Draws and hands the frame to the kernel, and says what became of each element. None if
    /// nothing changed.
    pub fn render(
        &mut self,
        renderer: &mut GlesRenderer,
        painter: &mut Painter,
        cursor: &mut Cursor,
        state: &State,
    ) -> Result<Option<RenderElementStates>, Box<dyn Error>> {
        let started = Instant::now();
        let mut elements = cursor.over(renderer, state, &self.output)?;
        elements.extend(painter.elements(renderer, state, &self.output)?);
        let frame = self.compositor.render_frame(
            renderer,
            &elements,
            background(state),
            FrameFlags::DEFAULT,
        )?;
        if frame.is_empty {
            return Ok(None);
        }
        // Some drivers cannot be told to wait for the drawing: then we do.
        if frame.needs_sync()
            && let PrimaryPlaneElement::Swapchain(drawn) = &frame.primary_element
        {
            let waiting = Instant::now();
            drawn.sync.wait()?;
            painter.timings.waited(waiting.elapsed());
        }
        painter.took(started);
        let scanned_out = matches!(frame.primary_element, PrimaryPlaneElement::Element(_));
        painter
            .timings
            .plane(scanned_out, frame.overlay_elements.len());
        let states = frame.states.clone();
        let feedback = state.feedback_for(&self.output);
        self.compositor.queue_frame(feedback)?;
        Ok(Some(states))
    }
}
