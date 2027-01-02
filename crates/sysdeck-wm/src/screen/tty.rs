//! The screen with no host: the monitors of the graphics cards, driven through the kernel (DRM),
//! with the session, the keyboard and the pointer that `libseat` and `libinput` give. `Cards`
//! is all of them; `Tty` is one card, with its monitors.

use std::error::Error;
use std::path::Path;

use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::allocator::format::FormatSet;
use sysdeck_compositor::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use sysdeck_compositor::backend::drm::exporter::gbm::{GbmFramebufferExporter, NodeFilter};
use sysdeck_compositor::backend::drm::{
    DrmDevice, DrmDeviceFd, DrmEventMetadata, DrmNode, NodeType,
};
use sysdeck_compositor::backend::renderer::gles::GlesRenderer;
use sysdeck_compositor::backend::renderer::multigpu::GpuManager;
use sysdeck_compositor::backend::renderer::multigpu::gbm::GbmGlesBackend;
use sysdeck_compositor::backend::session::Session;
use sysdeck_compositor::backend::session::libseat::LibSeatSession;
use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::reexports::drm::control::{connector, crtc};
use sysdeck_compositor::reexports::rustix::fs::OFlags;
use sysdeck_compositor::utils::DeviceFd;
use sysdeck_monitors::Entry;

use super::cursor::Cursor;
use super::latency::vblank_time;
use super::{Painter, ask_for_frames, capture, dmabuf, syncobj};
use crate::app::App;
use crate::state::State;
use crate::timing::seen;
pub use cards::Cards;
use monitor::{Monitor, Outputs, Queued};
use on_renderer::Primary;
use timers::monotonic_now;

#[macro_use]
mod on_renderer;
mod card;
mod cards;
mod color;
mod connectors;
mod described;
mod edid;
mod events;
mod gamut;
// Driving an output in HDR: whether it is wanted, and what is asked of the card (`docs/design/color.md`).
mod hdr;
mod hotplug;
mod late;
mod lease;
mod mirror;
mod monitor;
mod reach;
mod retry;
mod timers;

/// One graphics card and the monitors on it.
pub struct Tty {
    /// The place among the cards that are driven: the first is 0.
    index: usize,
    /// The card that draws for this one: itself for the first.
    primary: DrmNode,
    gbm: GbmDevice<DrmDeviceFd>,
    /// What goes before the name of a connector, so that two cards that both have a `DP-1` are
    /// told apart: nothing for the first.
    prefix: String,
    /// The card, and the monitors on it: the manager is the one that makes each monitor's output,
    /// and the one that knows what to do when the card refuses one more.
    outputs: Outputs,
    gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    node: DrmNode,
    /// What the renderer can draw into.
    formats: FormatSet,
    monitors: Vec<Monitor>,
    /// What each monitor said of itself the last time they were looked at.
    seen: Vec<Entry>,
    cursor: Cursor,
    pub(super) painter: Painter,
    events: LoopHandle<'static, App>,
    /// False while another console is on the screen.
    active: bool,
}

impl Tty {
    /// Opens a card. The first one is also where the programs' buffers and the pictures of the
    /// screen are taken; every card has its own headsets.
    fn open(
        events: &LoopHandle<'static, App>,
        state: &mut State,
        session: &mut LibSeatSession,
        index: usize,
        path: &Path,
        primary: Option<&Primary>,
    ) -> Result<Self, Box<dyn Error>> {
        let flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
        let card = DrmDeviceFd::new(DeviceFd::from(session.open(path, flags)?));
        let (drm, drm_events) = DrmDevice::new(card.clone(), true)?;
        let gbm = GbmDevice::new(card.clone())?;
        let node = DrmNode::from_file(&card)?;
        let mut gpus = GpuManager::new(GbmGlesBackend::default())?;
        gpus.as_mut().add_node(node, gbm.clone())?;
        // A card after the first is drawn for by the first, which this one has to know.
        if let Some(first) = primary {
            gpus.as_mut().add_node(first.node, first.gbm.clone())?;
        }
        let formats = match primary {
            Some(first) => first.formats.clone(),
            None => {
                let mut renderer = gpus.single_renderer(&node)?;
                let renderer: &mut GlesRenderer = renderer.as_mut();
                dmabuf::offer(renderer, state);
                state
                    .capture
                    .offer(renderer, node.dev_path_with_type(NodeType::Primary));
                syncobj::offer(renderer, state);
                renderer.egl_context().dmabuf_render_formats().clone()
            }
        };
        events::listen_card(events, session, index, node, drm_events)?;
        let outputs = Outputs::new(
            drm,
            GbmAllocator::new(
                gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            ),
            GbmFramebufferExporter::new(gbm.clone(), NodeFilter::All),
            Some(gbm.clone()),
            [Fourcc::Argb8888, Fourcc::Xrgb8888],
            formats.clone(),
        );
        state.offer_leases(node, card);
        Ok(Self {
            index,
            primary: primary.map_or(node, |first| first.node),
            gbm,
            prefix: card::prefix_of(index),
            outputs,
            gpus,
            node,
            formats,
            monitors: Vec::new(),
            seen: Vec::new(),
            cursor: Cursor::new(),
            painter: Painter::new(),
            events: events.clone(),
            active: true,
        })
    }

    /// What the cards after this one need of it.
    fn as_primary(&self) -> Primary {
        Primary {
            node: self.node,
            gbm: self.gbm.clone(),
            formats: self.formats.clone(),
        }
    }

    fn take_buffers(&mut self, state: &mut State) {
        match self.gpus.single_renderer(&self.node) {
            Ok(mut renderer) => {
                dmabuf::take_buffers(renderer.as_mut(), state);
                capture::if_asked(renderer.as_mut(), &mut self.painter, state);
                let cursor = Some(&mut self.cursor);
                capture::serve(renderer.as_mut(), &mut self.painter, cursor, state);
            }
            Err(error) => eprintln!("sysdeck-wm: no renderer: {error}"),
        }
    }

    /// Draws the monitors of the card that changed and have no frame on the way. `all`: the
    /// screens changed, so every one did.
    fn redraw_if_needed(&mut self, all: bool, state: &mut State) {
        if all {
            self.monitors.iter_mut().for_each(|m| m.dirty = true);
        }
        // One frame at a time on each: the next is drawn when this one is on the monitor, and
        // when its time comes if it is drawn late.
        let ready: Vec<_> = self
            .monitors
            .iter()
            .filter(|m| m.dirty && m.queued.is_none() && !m.holding)
            .map(|m| m.connector)
            .collect();
        for connector in ready {
            self.draw(connector, state);
        }
    }

    fn draw(&mut self, connector: connector::Handle, state: &mut State) {
        let Some(monitor) = self.monitors.iter_mut().find(|m| m.connector == connector) else {
            return;
        };
        monitor.dirty = false;
        let drawn = on_renderer!(self, renderer => {
            monitor.render(renderer, &mut self.painter, &mut self.cursor, state)
        });
        if let Some(late) = &mut monitor.late {
            late.drawn(monotonic_now(), matches!(drawn, Ok(Some(_))));
        }
        match drawn {
            Ok(Some(states)) => {
                monitor.retry.drawn();
                monitor.queued = Some(Queued {
                    locked: state.lock.is_locked(),
                    mark: state.latency.committed(),
                });
                state.screen_drawn(&monitor.output);
                let scanout = monitor
                    .feedback
                    .as_ref()
                    .map(|feedback| (feedback, &states));
                ask_for_frames(state, &monitor.output, scanout);
            }
            // The monitor already shows exactly this.
            Ok(None) => {
                state.nothing_new_on(&monitor.output);
                monitor.retry.drawn();
                if state.lock.is_locked() {
                    state.locked_frame_shown(&monitor.output);
                }
                self.ask_for_frames_later(connector);
            }
            Err(error) => {
                eprintln!("sysdeck-wm: could not draw: {error}");
                // The first frame of an output in HDR is its modeset: if the card refuses it, HDR is
                // put back and the screens are told.
                if monitor.hdr_commit_failed() {
                    state.refresh_color_support();
                    state.hdr_changed = true;
                }
                // Nothing was queued and no program was asked for a frame: without a new try the
                // screen would stay as it was until something else changed.
                match monitor.retry.failed() {
                    Some(wait) => self.draw_again_in(connector, wait),
                    // The card keeps refusing: the programs are asked to draw, so each change of
                    // theirs tries once more and nothing waits for a clock.
                    None => ask_for_frames(state, &monitor.output, None),
                }
            }
        }
    }

    /// The frame queued on a monitor is seen.
    fn shown(&mut self, crtc: crtc::Handle, when: Option<DrmEventMetadata>, state: &mut State) {
        self.hold(
            crtc,
            when.and_then(|metadata| vblank_time(metadata.time)),
            state,
        );
        let Some(monitor) = self.monitors.iter_mut().find(|m| m.crtc == crtc) else {
            return;
        };
        state.refreshed(&monitor.output);
        match monitor.scanout.frame_submitted() {
            Ok(Some(feedback)) => {
                monitor.hdr_shown_once();
                seen(feedback, &monitor.output, when);
            }
            Ok(None) => monitor.hdr_shown_once(),
            Err(error) => eprintln!("sysdeck-wm: a frame was lost: {error}"),
        }
        let Some(frame) = monitor.queued.take() else {
            return;
        };
        state.latency.shown(frame.mark, when);
        if frame.locked {
            state.locked_frame_shown(&monitor.output);
        }
    }

    /// Another console takes the screen.
    fn pause(&mut self) {
        self.active = false;
        self.outputs.pause();
    }

    /// The screen is ours again: what the card forgot is given back.
    fn resume(&mut self) {
        if let Err(error) = self.outputs.device_mut().activate(false) {
            eprintln!("sysdeck-wm: the screen did not come back: {error}");
        }
        for monitor in &mut self.monitors {
            // Not `activate` of the manager, which resets them too: it says nothing when one
            // fails, and here nobody listens to the log.
            let reset = monitor
                .scanout
                .with_compositor(|compositor| compositor.reset_state());
            if let Err(error) = reset {
                eprintln!("sysdeck-wm: a monitor did not come back: {error}");
            }
            monitor.queued = None;
            // The card may have forgotten the table with the screen.
            monitor.tinted = None;
            monitor.corrected = false;
        }
        self.active = true;
    }
}
