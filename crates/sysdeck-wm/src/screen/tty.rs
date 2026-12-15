//! The screen with no host: the monitors of one graphics card, driven through the kernel (DRM),
//! with the session, the keyboard and the pointer that `libseat` and `libinput` give.

use std::error::Error;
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
use smithay::reexports::input::Libinput;
use smithay::reexports::rustix::fs::OFlags;
use smithay::utils::DeviceFd;

use super::cursor::Cursor;
use super::{Painter, Screen, ask_for_frames, capture, dmabuf, syncobj};
use crate::app::App;
use crate::state::State;
use crate::timing::seen;
use monitor::{Monitor, Outputs, Queued};

mod card;
mod color;
mod connectors;
mod edid;
mod events;
mod gamut;
mod hotplug;
mod lease;
mod mirror;
mod monitor;

/// How long a program waits for its next frame when nothing on the screen changed.
const IDLE_FRAME: Duration = Duration::from_millis(16);

pub struct Tty {
    session: LibSeatSession,
    libinput: Libinput,
    /// The card, and the monitors on it: the manager is the one that makes each monitor's output,
    /// and the one that knows what to do when the card refuses one more.
    outputs: Outputs,
    gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    card: DrmNode,
    /// What the renderer can draw into.
    formats: FormatSet,
    monitors: Vec<Monitor>,
    cursor: Cursor,
    pub(super) painter: Painter,
    events: LoopHandle<'static, App>,
    /// False while another console is on the screen.
    active: bool,
}

impl Tty {
    pub fn open(
        events: &LoopHandle<'static, App>,
        state: &mut State,
    ) -> Result<Self, Box<dyn Error>> {
        let (mut session, seat_events) = LibSeatSession::new()?;
        let seat = session.seat();
        let path = card::chosen(&seat)?;
        let flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
        let card = DrmDeviceFd::new(DeviceFd::from(session.open(&path, flags)?));
        let (drm, drm_events) = DrmDevice::new(card.clone(), true)?;
        let gbm = GbmDevice::new(card.clone())?;
        let node = DrmNode::from_file(&card)?;
        let mut gpus = GpuManager::new(GbmGlesBackend::default())?;
        gpus.as_mut().add_node(node, gbm.clone())?;
        let formats = {
            let mut renderer = gpus.single_renderer(&node)?;
            let renderer: &mut GlesRenderer = renderer.as_mut();
            dmabuf::offer(renderer, state);
            state
                .capture
                .offer(renderer, node.dev_path_with_type(NodeType::Primary));
            syncobj::offer(renderer, state);
            renderer.egl_context().dmabuf_render_formats().clone()
        };
        let libinput = events::listen(events, &session, node, drm_events, seat_events)?;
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
        let mut tty = Self {
            session,
            libinput,
            outputs,
            gpus,
            card: node,
            formats,
            monitors: Vec::new(),
            cursor: Cursor::new(),
            painter: Painter::new(),
            events: events.clone(),
            active: true,
        };
        state.follow_wishes(events);
        color::follow_the_clock(events);
        state.offer_leases(node, card.clone());
        tty.scan(state);
        if tty.monitors.is_empty() {
            return Err("no monitor is connected".into());
        }
        state.on_bare_screen();
        state.offer_presentation();
        // Programs name a shape only if we can draw it.
        if tty.cursor.has_theme() {
            state.offer_cursor_shapes();
        }
        // The pointer starts where it is seen.
        state.point_at_the_middle();
        Ok(tty)
    }

    /// Applies what is wanted of the monitors; on return if another console has the screen.
    pub fn set_up_again(&mut self, state: &mut State) {
        if self.active {
            self.scan(state);
        }
    }

    pub fn take_buffers(&mut self, state: &mut State) {
        match self.gpus.single_renderer(&self.card) {
            Ok(mut renderer) => {
                dmabuf::take_buffers(renderer.as_mut(), state);
                capture::if_asked(renderer.as_mut(), &mut self.painter, state);
                let cursor = Some(&mut self.cursor);
                capture::serve(renderer.as_mut(), &mut self.painter, cursor, state);
            }
            Err(error) => eprintln!("sysdeck-wm: no renderer: {error}"),
        }
    }

    pub fn redraw_if_needed(&mut self, state: &mut State) {
        if let Some(console) = state.switch_to.take()
            && let Err(error) = self.session.change_vt(console)
        {
            eprintln!("sysdeck-wm: could not change console: {error}");
        }
        if !self.active {
            return;
        }
        if std::mem::take(&mut state.needs_redraw) {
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
        let drawn = self
            .gpus
            .single_renderer(&self.card)
            .map_err(Box::<dyn Error>::from)
            .and_then(|mut renderer| {
                monitor.render(
                    renderer.as_mut(),
                    &mut self.painter,
                    &mut self.cursor,
                    state,
                )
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
        let Some(monitor) = self.monitors.iter_mut().find(|m| m.connector == connector) else {
            return;
        };
        if monitor.waiting {
            return;
        }
        let timer = Timer::from_duration(IDLE_FRAME);
        let inserted = self.events.insert_source(timer, move |_, _, app| {
            app.on_tty(|screen, state| {
                let found = screen
                    .monitors
                    .iter_mut()
                    .find(|m| m.connector == connector);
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

    /// Another console takes the screen and the input.
    fn pause(&mut self) {
        self.active = false;
        self.libinput.suspend();
        self.outputs.pause();
    }

    fn resume(&mut self, state: &mut State) {
        if self.libinput.resume().is_err() {
            eprintln!("sysdeck-wm: the keyboard and the pointer did not come back");
        }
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
        // Monitors may have come or gone while we were away.
        self.scan(state);
    }
}

impl App {
    fn on_tty(&mut self, act: impl FnOnce(&mut Tty, &mut State)) {
        if let Screen::Tty(screen) = &mut self.screen {
            act(screen, &mut self.state);
        }
    }
}
