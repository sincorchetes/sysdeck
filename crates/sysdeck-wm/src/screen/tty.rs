//! The screen with no host: one monitor, driven through the kernel (DRM), with the session,
//! the keyboard and the pointer that `libseat` and `libinput` give.

use std::error::Error;
use std::time::{Duration, Instant};

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::compositor::{DrmCompositor, FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::{GbmFramebufferExporter, NodeFilter};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmNode};
use smithay::backend::input::InputTime;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::multigpu::GpuManager;
use smithay::backend::renderer::multigpu::gbm::GbmGlesBackend;
use smithay::backend::session::Session;
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::udev::{all_gpus, primary_gpu};
use smithay::output::Output;
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::input::Libinput;
use smithay::reexports::rustix::fs::OFlags;
use smithay::utils::DeviceFd;

use super::cursor::Cursor;
use super::{Painter, Screen, ask_for_frames, background, capture, dmabuf, syncobj};
use crate::app::App;
use crate::state::State;

mod events;
mod monitor;

type Compositor =
    DrmCompositor<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

/// How long a program waits for its next frame when nothing on the screen changed.
const IDLE_FRAME: Duration = Duration::from_millis(16);

/// A frame handed to the kernel and not yet on the monitor.
struct Queued {
    /// Whether it was drawn locked, so the locker can be told once it is seen.
    locked: bool,
}

pub struct Tty {
    session: LibSeatSession,
    libinput: Libinput,
    drm: DrmDevice,
    gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    card: DrmNode,
    compositor: Compositor,
    output: Output,
    cursor: Cursor,
    pub(super) painter: Painter,
    events: LoopHandle<'static, App>,
    queued: Option<Queued>,
    /// A timer will ask for frames: there is no vblank to do it.
    waiting: bool,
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
        let path = match primary_gpu(&seat)? {
            Some(path) => path,
            None => all_gpus(&seat)?
                .into_iter()
                .next()
                .ok_or("there is no graphics card")?,
        };
        let flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
        let card = DrmDeviceFd::new(DeviceFd::from(session.open(&path, flags)?));
        let (mut drm, drm_events) = DrmDevice::new(card.clone(), true)?;
        let gbm = GbmDevice::new(card.clone())?;
        let node = DrmNode::from_file(&card)?;
        let mut gpus = GpuManager::new(GbmGlesBackend::default())?;
        gpus.as_mut().add_node(node, gbm.clone())?;

        let (surface, output) = monitor::first(&mut drm, &state.display)?;
        let formats = {
            let mut renderer = gpus.single_renderer(&node)?;
            let renderer: &mut GlesRenderer = renderer.as_mut();
            dmabuf::offer(renderer, state);
            syncobj::offer(renderer, state);
            renderer.egl_context().dmabuf_render_formats().clone()
        };
        let compositor = DrmCompositor::new(
            &output,
            surface,
            None,
            GbmAllocator::new(
                gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            ),
            GbmFramebufferExporter::new(gbm.clone(), NodeFilter::All),
            [Fourcc::Argb8888, Fourcc::Xrgb8888],
            formats,
            drm.cursor_size(),
            Some(gbm),
        )?;
        state.space.map_output(&output, (0, 0));
        state.on_bare_screen();
        point_at_the_middle(state);

        let libinput = events::listen(events, &session, drm_events, seat_events)?;
        Ok(Self {
            session,
            libinput,
            drm,
            gpus,
            card: node,
            compositor,
            output,
            cursor: Cursor::new(),
            painter: Painter::new(),
            events: events.clone(),
            queued: None,
            waiting: false,
            active: true,
        })
    }

    pub fn take_buffers(&mut self, state: &mut State) {
        match self.gpus.single_renderer(&self.card) {
            Ok(mut renderer) => {
                dmabuf::take_buffers(renderer.as_mut(), state);
                capture::if_asked(renderer.as_mut(), &mut self.painter, state);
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
        // One frame at a time: the next one is drawn when this one is on the monitor.
        if !state.needs_redraw || self.queued.is_some() || !self.active {
            return;
        }
        state.needs_redraw = false;
        match self.render(state) {
            Ok(true) => {
                self.queued = Some(Queued {
                    locked: state.lock.is_locked(),
                });
                ask_for_frames(state, &self.output);
            }
            // The monitor already shows exactly this.
            Ok(false) => {
                state.lock.shown();
                self.ask_for_frames_later();
            }
            Err(error) => eprintln!("sysdeck-wm: could not draw: {error}"),
        }
    }

    /// Draws and hands the frame to the kernel. False if nothing changed.
    fn render(&mut self, state: &State) -> Result<bool, Box<dyn Error>> {
        let started = Instant::now();
        let mut renderer = self.gpus.single_renderer(&self.card)?;
        let renderer: &mut GlesRenderer = renderer.as_mut();
        let at = state.seat.get_pointer().map(|p| p.current_location());
        let mut elements = self
            .cursor
            .elements(renderer, &state.cursor, at.unwrap_or_default())?;
        elements.extend(self.painter.elements(renderer, state)?);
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
        self.painter.took(started);
        self.compositor.queue_frame(())?;
        Ok(true)
    }

    fn ask_for_frames_later(&mut self) {
        if self.waiting {
            return;
        }
        let timer = Timer::from_duration(IDLE_FRAME);
        let inserted = self.events.insert_source(timer, |_, _, app| {
            if let Screen::Tty(screen) = &mut app.screen {
                screen.waiting = false;
                ask_for_frames(&mut app.state, &screen.output);
            }
            TimeoutAction::Drop
        });
        self.waiting = inserted.is_ok();
    }

    /// The frame queued is on the monitor.
    fn shown(&mut self, state: &mut State) {
        if let Err(error) = self.compositor.frame_submitted() {
            eprintln!("sysdeck-wm: a frame was lost: {error}");
        }
        if self.queued.take().is_some_and(|frame| frame.locked) {
            state.lock.shown();
        }
    }

    /// Another console takes the screen and the input.
    fn pause(&mut self) {
        self.active = false;
        self.libinput.suspend();
        self.drm.pause();
    }

    fn resume(&mut self, state: &mut State) {
        if self.libinput.resume().is_err() {
            eprintln!("sysdeck-wm: the keyboard and the pointer did not come back");
        }
        if let Err(error) = self
            .drm
            .activate(false)
            .and_then(|()| self.compositor.reset_state())
        {
            eprintln!("sysdeck-wm: the screen did not come back: {error}");
        }
        self.active = true;
        self.queued = None;
        state.needs_redraw = true;
    }
}

impl App {
    fn on_tty(&mut self, act: impl FnOnce(&mut Tty, &mut State)) {
        if let Screen::Tty(screen) = &mut self.screen {
            act(screen, &mut self.state);
        }
    }
}

/// The pointer starts where it is seen.
fn point_at_the_middle(state: &mut State) {
    if let Some(screen) = state.screen_area() {
        let middle = |side: u32| f64::from(side) / 2.0;
        let at = (middle(screen.width), middle(screen.height)).into();
        state.point_at(at, InputTime::now());
    }
}
