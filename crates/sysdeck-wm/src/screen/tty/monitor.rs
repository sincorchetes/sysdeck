//! One monitor: the connector it is plugged into, what drives it and the frame on its way.

use std::error::Error;
use std::time::Instant;

use smithay::backend::allocator::gbm::GbmAllocator;
use smithay::backend::drm::DrmDeviceFd;
use smithay::backend::drm::compositor::{DrmCompositor, FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::GbmFramebufferExporter;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::output::Output;
use smithay::reexports::drm::control::{Mode, connector, crtc};
use smithay::reexports::wayland_server::backend::GlobalId;

use super::super::cursor::Cursor;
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
    pub queued: Option<Queued>,
    /// Something changed since it was last drawn.
    pub dirty: bool,
    /// A timer will ask for frames: there is no vblank to do it.
    pub waiting: bool,
}

impl Monitor {
    /// Draws and hands the frame to the kernel. False if nothing changed.
    pub fn render(
        &mut self,
        renderer: &mut GlesRenderer,
        painter: &mut Painter,
        cursor: &mut Cursor,
        state: &State,
    ) -> Result<bool, Box<dyn Error>> {
        let started = Instant::now();
        let mut elements = self.pointer(renderer, cursor, state)?;
        elements.extend(painter.elements(renderer, state, &self.output)?);
        let frame = self.compositor.render_frame(
            renderer,
            &elements,
            background(state),
            FrameFlags::DEFAULT,
        )?;
        if frame.is_empty {
            return Ok(false);
        }
        // Some drivers cannot be told to wait for the drawing: then we do.
        if frame.needs_sync()
            && let PrimaryPlaneElement::Swapchain(drawn) = &frame.primary_element
        {
            drawn.sync.wait()?;
        }
        painter.took(started);
        let feedback = state.feedback_for(&self.output);
        self.compositor.queue_frame(feedback)?;
        Ok(true)
    }

    /// The pointer, on the monitor it is over.
    fn pointer(
        &self,
        renderer: &mut GlesRenderer,
        cursor: &mut Cursor,
        state: &State,
    ) -> Result<Vec<super::super::elements::Element>, Box<dyn Error>> {
        let at = state.seat.get_pointer().map(|p| p.current_location());
        let at = at.unwrap_or_default();
        let corner = state.space.output_geometry(&self.output);
        let Some(corner) = corner.filter(|_| state.output_at(at) == Some(&self.output)) else {
            return Ok(Vec::new());
        };
        // A place on a screen less its corner: this cannot overflow.
        #[allow(clippy::arithmetic_side_effects)]
        let at = at - corner.loc.to_f64();
        let scale = self.output.current_scale().fractional_scale();
        Ok(cursor.elements(renderer, &state.cursor, at, scale)?)
    }
}
