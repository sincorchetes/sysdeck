//! One monitor: the connector it is plugged into, what drives it and the frame on its way.

use std::error::Error;
use std::time::Instant;

use sysdeck_compositor::backend::allocator::Buffer;
use sysdeck_compositor::backend::allocator::gbm::GbmAllocator;
use sysdeck_compositor::backend::drm::DrmDeviceFd;
use sysdeck_compositor::backend::drm::compositor::PrimaryPlaneElement;
use sysdeck_compositor::backend::drm::exporter::gbm::GbmFramebufferExporter;
use sysdeck_compositor::backend::drm::hdr::HdrOutput;
use sysdeck_compositor::backend::drm::output::{
    DrmOutput, DrmOutputManager, DrmOutputRenderElements,
};
use sysdeck_compositor::backend::renderer::element::{
    Element, Id, RenderElement, RenderElementStates,
};

use sysdeck_color::{Display, Ramp};
use sysdeck_compositor::desktop::utils::OutputPresentationFeedback;
use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::drm::control::{Mode, connector, crtc};
use sysdeck_compositor::reexports::wayland_server::backend::GlobalId;

use super::super::Shows;
use super::super::cursor::Cursor;
use super::super::dmabuf::SurfaceFeedback;
use super::super::fate::Candidacy;
use super::super::{Painter, background};
use super::hdr::{self, frame_flags};
use super::late::Late;
use super::mirror::{Shown, fitted};
use super::retry::Retry;
use crate::fitting::fit;
use crate::monitors::pixels_of;
use crate::screen::Mark;
use crate::state::State;

/// What drives one monitor: the output manager makes it, and takes it back when it is dropped.
pub type Scanout = DrmOutput<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    OutputPresentationFeedback,
    DrmDeviceFd,
>;

/// The card and every monitor on it. It also knows what to do when a card cannot drive one more
/// monitor, or a larger mode, at the bandwidth it has.
pub type Outputs = DrmOutputManager<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    OutputPresentationFeedback,
    DrmDeviceFd,
>;

/// A frame handed to the kernel and not yet on the monitor.
pub struct Queued {
    /// Whether it was drawn locked, so the locker can be told once it is seen.
    pub locked: bool,
    /// What the wait of this frame is measured from, to be told when it is seen.
    pub mark: Mark,
}

pub struct Monitor {
    pub connector: connector::Handle,
    pub crtc: crtc::Handle,
    pub mode: Mode,
    pub output: Output,
    /// What announces it to the clients.
    pub global: GlobalId,
    pub scanout: Scanout,
    /// What programs are told of the buffers to make for it; none if the planes said nothing.
    pub feedback: Option<SurfaceFeedback>,
    pub queued: Option<Queued>,
    /// Something changed since it was last drawn.
    pub dirty: bool,
    /// A timer will ask for frames: there is no vblank to do it.
    pub waiting: bool,
    /// A timer will draw it again: a draw failed.
    pub retrying: bool,
    /// How late in its refresh it is drawn, if that is asked for (`late`).
    pub late: Option<Late>,
    /// A timer lets it be drawn: it waits to be drawn late.
    pub holding: bool,
    /// How the draws that fail in a row are tried again.
    pub retry: Retry,
    /// The kernel refused an asynchronous page flip: the screen waits for the vblank until the
    /// window that wanted to tear is not there.
    pub tearing_refused: bool,
    /// The table of gamma it was given last; none if it was never given one.
    pub tinted: Option<Ramp>,
    /// The matrix that corrects its colors, if it is to have one.
    pub gamut: Option<sysdeck_color::Matrix>,
    /// The card has that matrix and the table that goes with it.
    pub corrected: bool,
    /// What the monitor says of itself, kept to describe it again when its HDR changes.
    pub display: Option<Display>,
    /// The HDR10 it is wanted in, if it is.
    pub hdr_wanted: Option<HdrOutput>,
    /// Where it is with HDR.
    pub hdr: hdr::state::State,
    /// A frame in HDR was seen on it, so HDR works.
    pub hdr_confirmed: bool,
}

impl Monitor {
    /// Draws and hands the frame to the kernel, and says what became of each element. None if
    /// nothing changed.
    pub fn render<R: Shows>(
        &mut self,
        renderer: &mut R,
        painter: &mut Painter,
        cursor: &mut Cursor,
        state: &State,
    ) -> Result<Option<RenderElementStates>, Box<dyn Error>> {
        let started = Instant::now();
        let Some(elements) = shown(&self.output, renderer, painter, cursor, state)? else {
            return Ok(None);
        };
        self.draw(renderer, painter, state, started, &elements)
    }

    /// Hands the elements to the card.
    fn draw<R: Shows, E: RenderElement<R>>(
        &mut self,
        renderer: &mut R,
        painter: &mut Painter,
        state: &State,
        started: Instant,
        elements: &[E],
    ) -> Result<Option<RenderElementStates>, Box<dyn Error>> {
        let flags = frame_flags(self.hdr);
        let frame = self.scanout.render_frame(
            renderer,
            elements,
            background(state, &self.output),
            flags,
        )?;
        if frame.is_empty {
            return Ok(None);
        }
        // Some drivers cannot be told to wait for the drawing: then we do. We also do while the
        // time of the card is measured (`SYSDECK_WM_TIMINGS`): that holds the flip back by what
        // the card takes, which the kernel would wait for all the same.
        let needs_sync = frame.needs_sync();
        if (needs_sync || painter.timings.measures_gpu())
            && let PrimaryPlaneElement::Swapchain(drawn) = &frame.primary_element
        {
            let waiting = Instant::now();
            drawn.sync.wait()?;
            let waited = waiting.elapsed();
            if needs_sync {
                painter.timings.waited(waited);
            }
            if painter.timings.measures_gpu() {
                painter.timings.drawn_by_card(waited);
            }
        }
        painter.took(started);
        if let PrimaryPlaneElement::Swapchain(drawn) = &frame.primary_element {
            painter.timings.drawn_into(Buffer::format(drawn.buffer()));
        }
        let scanned_out = matches!(frame.primary_element, PrimaryPlaneElement::Element(_));
        painter
            .timings
            .plane(scanned_out, frame.overlay_elements.len());
        let states = frame.states.clone();
        let focused_id = state
            .focused_surface()
            .map(|surface| Id::from_wayland_resource(&surface));
        let focused = focused_id
            .clone()
            .and_then(|id| states.element_render_state(id));
        let found = focused_id.and_then(|id| elements.iter().find(|element| *element.id() == id));
        let kind = found.map(Element::kind);
        // An element with no buffer of its own (its colors are converted) never goes to a plane.
        let has_buffer = found.map(|element| element.underlying_storage(renderer).is_some());
        painter.timings.focused_element(has_buffer);
        let candidacy = Candidacy::of(flags, kind);
        let feedback = state.feedback_for(&self.output);
        let tear = self.allow_tearing(state);
        if let Err(error) = self.scanout.queue_frame(feedback) {
            if tear {
                // The driver or the plane does not take it: the screen waits again.
                eprintln!("sysdeck-wm: the screen refused a page flip that may tear: {error}");
                self.tearing_refused = true;
                self.scanout
                    .with_compositor(|compositor| compositor.surface().set_async_page_flips(false));
                self.dirty = true;
            }
            return Err(error.into());
        }
        painter.timings.handed(focused, candidacy);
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
        self.scanout
            .with_compositor(|compositor| compositor.surface().set_async_page_flips(tear));
        tear
    }
}

/// What a monitor shows: the elements of its picture, from the front to the back. None if there is
/// nothing to draw for it.
pub fn shown<R: Shows>(
    output: &Output,
    renderer: &mut R,
    painter: &mut Painter,
    cursor: &mut Cursor,
    state: &State,
) -> Result<Option<Vec<Shown<R>>>, Box<dyn Error>> {
    // A mirror shows what the screen it mirrors shows, scaled to fit.
    let Some(source) = state.mirror_source(output) else {
        let mut elements = cursor.over(renderer, state, output)?;
        elements.extend(painter.elements(renderer, state, output)?);
        return Ok(Some(elements.into_iter().map(Shown::from).collect()));
    };
    let mut elements = cursor.over(renderer, state, &source)?;
    elements.extend(painter.elements(renderer, state, &source)?);
    let sizes = pixels_of(&source).zip(pixels_of(output));
    let Some((scale, offset)) = sizes.and_then(|(from, to)| fit(from, to)) else {
        return Ok(None);
    };
    let elements = fitted(elements, scale, offset);
    Ok(Some(elements.into_iter().map(Shown::from).collect()))
}

/// What every monitor shows now, for the output manager. When the card cannot take one more
/// monitor, or a larger mode, at the bandwidth it has, the manager draws the other monitors again
/// without their overlay planes; with this they keep their picture instead of going black.
pub fn all_shown<R: Shows>(
    monitors: &[Monitor],
    renderer: &mut R,
    painter: &mut Painter,
    cursor: &mut Cursor,
    state: &State,
) -> DrmOutputRenderElements<R, Shown<R>> {
    let mut all = DrmOutputRenderElements::with_capacity(monitors.len());
    for monitor in monitors {
        match shown(&monitor.output, renderer, painter, cursor, state) {
            Ok(Some(elements)) => all.add_output(
                &monitor.crtc,
                background(state, &monitor.output).into(),
                elements,
            ),
            Ok(None) => {}
            Err(error) => eprintln!(
                "sysdeck-wm: {} cannot be drawn again for now: {error}",
                monitor.output.name()
            ),
        }
    }
    all
}
