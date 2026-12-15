//! One monitor: the connector it is plugged into, what drives it and the frame on its way.

use std::error::Error;
use std::time::Instant;

use smithay::backend::allocator::gbm::GbmAllocator;
use smithay::backend::drm::DrmDeviceFd;
use smithay::backend::drm::compositor::{DrmCompositor, FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::GbmFramebufferExporter;
use smithay::backend::renderer::element::{Id, RenderElement, RenderElementStates};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::output::Output;
use smithay::reexports::drm::control::{Mode, connector, crtc};
use smithay::reexports::wayland_server::backend::GlobalId;
use sysdeck_color::Ramp;

use super::super::cursor::Cursor;
use super::super::dmabuf::SurfaceFeedback;
use super::super::{Painter, background};
use super::mirror::{fit, fitted};
use crate::monitors::pixels_of;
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
    /// The kernel refused an asynchronous page flip: the screen waits for the vblank until the
    /// window that wanted to tear is not there.
    pub tearing_refused: bool,
    /// The table of gamma it was given last; none if it was never given one.
    pub tinted: Option<Ramp>,
    /// The matrix that corrects its colors, if it is to have one.
    pub gamut: Option<sysdeck_color::Matrix>,
    /// The card has that matrix and the table that goes with it.
    pub corrected: bool,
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
        // A mirror shows what the screen it mirrors shows, scaled to fit.
        let Some(source) = state.mirror_source(&self.output) else {
            let mut elements = cursor.over(renderer, state, &self.output)?;
            elements.extend(painter.elements(renderer, state, &self.output)?);
            return self.draw(renderer, painter, state, started, &elements);
        };
        let mut elements = cursor.over(renderer, state, &source)?;
        elements.extend(painter.elements(renderer, state, &source)?);
        let sizes = pixels_of(&source).zip(pixels_of(&self.output));
        let Some((scale, offset)) = sizes.and_then(|(from, to)| fit(from, to)) else {
            return Ok(None);
        };
        let elements = fitted(elements, scale, offset);
        self.draw(renderer, painter, state, started, &elements)
    }

    /// Hands the elements to the card.
    fn draw<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        painter: &mut Painter,
        state: &State,
        started: Instant,
        elements: &[E],
    ) -> Result<Option<RenderElementStates>, Box<dyn Error>> {
        let frame = self.compositor.render_frame(
            renderer,
            elements,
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
        let focused = state
            .focused_surface()
            .and_then(|surface| states.element_render_state(Id::from_wayland_resource(&surface)));
        let feedback = state.feedback_for(&self.output);
        let tear = self.allow_tearing(state);
        if let Err(error) = self.compositor.queue_frame(feedback) {
            if tear {
                // The driver or the plane does not take it: the screen waits again.
                eprintln!("sysdeck-wm: the screen refused a page flip that may tear: {error}");
                self.tearing_refused = true;
                self.compositor.surface().set_async_page_flips(false);
                self.dirty = true;
            }
            return Err(error.into());
        }
        painter.timings.handed(focused);
        Ok(Some(states))
    }

    /// Whether the frame that follows is flipped at once, as the window that fills the screen
    /// asked for and the kernel has not refused.
    fn allow_tearing(&mut self, state: &State) -> bool {
        let wanted = state.wants_tearing(&self.output);
        if !wanted {
            self.tearing_refused = false;
        }
        let tear = wanted && !self.tearing_refused;
        self.compositor.surface().set_async_page_flips(tear);
        tear
    }
}
