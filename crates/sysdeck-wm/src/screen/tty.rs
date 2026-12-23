//! The screen with no host: the monitors of the graphics cards, driven through the kernel (DRM),
//! with the session, the keyboard and the pointer that `libseat` and `libinput` give. `Cards`
//! is all of them; `Tty` is one card, with its monitors.

use std::error::Error;
use std::path::Path;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::format::FormatSet;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::exporter::gbm::{GbmFramebufferExporter, NodeFilter};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmEventMetadata, DrmNode, NodeType};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::multigpu::GpuManager;
use smithay::backend::renderer::multigpu::gbm::GbmGlesBackend;
use smithay::backend::session::Session;
use smithay::backend::session::libseat::LibSeatSession;
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::drm::control::{connector, crtc};
use smithay::reexports::rustix::fs::OFlags;
use smithay::utils::DeviceFd;
use sysdeck_monitors::Entry;

use super::cursor::Cursor;
use super::{Painter, Screen, ask_for_frames, capture, dmabuf, syncobj};
use crate::app::App;
use crate::state::State;
use crate::timing::seen;
pub use cards::Cards;
use monitor::{Monitor, Outputs, Queued};
use on_renderer::Primary;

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
// Pure decisions for driving an output in HDR (stage 4, PR 2); nothing calls them until the output is wired.
#[expect(
    dead_code,
    reason = "PR 3 wires it: the expectation then fails and this line goes"
)]
mod hdr;
mod hotplug;
mod lease;
mod mirror;
mod monitor;

/// How long a program waits for its next frame when nothing on the screen changed.
const IDLE_FRAME: Duration = Duration::from_millis(16);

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
        // One frame at a time on each: the next is drawn when this one is on the monitor.
        let ready: Vec<_> = self
            .monitors
            .iter()
            .filter(|m| m.dirty && m.queued.is_none())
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
        match drawn {
            Ok(Some(states)) => {
                monitor.queued = Some(Queued {
                    locked: state.lock.is_locked(),
                });
                state.capture.screen_drawn();
                let scanout = monitor
                    .feedback
                    .as_ref()
                    .map(|feedback| (feedback, &states));
                ask_for_frames(state, &monitor.output, scanout);
            }
            // The monitor already shows exactly this.
            Ok(None) => {
                if state.lock.is_locked() {
                    state.locked_frame_shown(&monitor.output);
                }
                self.ask_for_frames_later(connector);
            }
            Err(error) => eprintln!("sysdeck-wm: could not draw: {error}"),
        }
    }

    fn ask_for_frames_later(&mut self, connector: connector::Handle) {
        let index = self.index;
        let Some(monitor) = self.monitors.iter_mut().find(|m| m.connector == connector) else {
            return;
        };
        if monitor.waiting {
            return;
        }
        let timer = Timer::from_duration(IDLE_FRAME);
        let inserted = self.events.insert_source(timer, move |_, _, app| {
            app.on_card(index, |card, state| {
                let found = card.monitors.iter_mut().find(|m| m.connector == connector);
                if let Some(monitor) = found {
                    monitor.waiting = false;
                    ask_for_frames(state, &monitor.output, None);
                }
            });
            TimeoutAction::Drop
        });
        monitor.waiting = inserted.is_ok();
    }

    /// The frame queued on a monitor is seen.
    fn shown(&mut self, crtc: crtc::Handle, when: Option<DrmEventMetadata>, state: &mut State) {
        let Some(monitor) = self.monitors.iter_mut().find(|m| m.crtc == crtc) else {
            return;
        };
        match monitor.scanout.frame_submitted() {
            Ok(Some(feedback)) => seen(feedback, &monitor.output, when),
            Ok(None) => {}
            Err(error) => eprintln!("sysdeck-wm: a frame was lost: {error}"),
        }
        if monitor.queued.take().is_some_and(|frame| frame.locked) {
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

impl App {
    fn on_tty(&mut self, act: impl FnOnce(&mut Cards, &mut State)) {
        if let Screen::Tty(screen) = &mut self.screen {
            act(screen, &mut self.state);
        }
    }

    /// What one card does, if there is one in that place.
    fn on_card(&mut self, index: usize, act: impl FnOnce(&mut Tty, &mut State)) {
        self.on_tty(|cards, state| {
            if let Some(card) = cards.card_mut(index) {
                act(card, state);
            }
        });
    }
}
