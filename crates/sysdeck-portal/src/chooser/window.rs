//! The window of the choice: there only while a program is asking, in the middle of the screen,
//! over everything and with the keyboard to itself, so that what is shared is what the user
//! chose and nothing else answers for them.

use std::error::Error;
use std::sync::mpsc;
use std::time::Duration;

use sysdeck_canvas::{Writer, scale_of};
use sysdeck_client_toolkit::compositor::CompositorState;
use sysdeck_client_toolkit::output::OutputState;
use sysdeck_client_toolkit::reexports::calloop::channel::{self, Event};
use sysdeck_client_toolkit::reexports::calloop::{EventLoop, LoopHandle, RegistrationToken};
use sysdeck_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use sysdeck_client_toolkit::reexports::client::globals::registry_queue_init;
use sysdeck_client_toolkit::reexports::client::protocol::wl_shm;
use sysdeck_client_toolkit::reexports::client::{Connection, QueueHandle};
use sysdeck_client_toolkit::registry::RegistryState;
use sysdeck_client_toolkit::seat::SeatState;
use sysdeck_client_toolkit::shell::WaylandSurface;
use sysdeck_client_toolkit::shell::wlr_layer::{
    KeyboardInteractivity, Layer, LayerShell, LayerSurface,
};
use sysdeck_client_toolkit::shm::Shm;
use sysdeck_client_toolkit::shm::slot::SlotPool;

use super::Ask;
use super::choice::{Choice, Key, Verdict};
use super::paint::{Sheet, WIDTH};
use crate::oneshot;
use crate::sharer::{Wanted, Withdrawn};

mod events;
mod pointer;
mod watch;

/// How often the window looks at whether the program took its request back.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// What is being asked now, and how to answer.
struct Current {
    app: String,
    choice: Choice,
    wanted: Wanted,
    answer: oneshot::Sender<Option<Vec<usize>>>,
    withdrawn: Withdrawn,
}

pub struct Window {
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub seats: SeatState,
    pub shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    pool: SlotPool,
    writer: Writer,
    current: Option<Current>,
    surface: Option<LayerSurface>,
    configured: bool,
    /// The pixels drawn to each of the screen.
    scale: u32,
    queue: QueueHandle<Window>,
    loop_handle: LoopHandle<'static, Window>,
    /// The timer that looks at whether the request was taken back: there only while one is open.
    watch: Option<RegistrationToken>,
    dirty: bool,
    closed: bool,
}

/// Opens the window's own queue on the connection and serves the asks until the channel closes.
pub fn run(
    connection: &Connection,
    asks: channel::Channel<Ask>,
    ready: &mpsc::Sender<Result<(), String>>,
) -> Result<(), Box<dyn Error>> {
    let (globals, queue) = registry_queue_init::<Window>(connection)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Window> = EventLoop::try_new()?;
    let shm = Shm::bind(&globals, &handle)?;
    let mut window = Window {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        compositor: CompositorState::bind(&globals, &handle)?,
        layer_shell: LayerShell::bind(&globals, &handle)?,
        pool: SlotPool::new(4096, &shm)?,
        shm,
        writer: Writer::monospace(),
        current: None,
        surface: None,
        configured: false,
        scale: 1,
        queue: handle,
        loop_handle: events.handle(),
        watch: None,
        dirty: false,
        closed: false,
    };
    WaylandSource::new(connection.clone(), queue).insert(events.handle())?;
    events
        .handle()
        .insert_source(asks, |event, _, window| match event {
            Event::Msg(ask) => window.take(ask),
            // The portal is gone: there is nothing left to ask for.
            Event::Closed => window.closed = true,
        })?;
    // Everything it needs is bound: the portal can ask.
    let _ = ready.send(Ok(()));
    while !window.closed {
        events.dispatch(None, &mut window)?;
        window.draw_if_dirty();
    }
    Ok(())
}

impl Window {
    /// One question at a time: another that comes while one is open is not shown.
    fn take(&mut self, ask: Ask) {
        let Some(choice) = Choice::new(ask.items)
            .map(|choice| choice.several(ask.wanted.multiple))
            .filter(|_| self.current.is_none())
        else {
            return;
        };
        self.current = Some(Current {
            app: ask.app,
            wanted: ask.wanted,
            choice,
            answer: ask.answer,
            withdrawn: ask.withdrawn,
        });
        self.watch_withdrawal();
        self.dirty = true;
    }

    pub fn press(&mut self, key: Key) {
        let Some(current) = &mut self.current else {
            return;
        };
        match current.choice.handle(key) {
            Verdict::Open => {}
            Verdict::Chosen(indexes) => self.finish(Some(indexes)),
            Verdict::Cancelled => self.finish(None),
        }
        self.dirty = true;
    }

    /// A click at `y` logical pixels from the top of the window.
    pub fn click(&mut self, y: f64) {
        let Some(current) = &mut self.current else {
            return;
        };
        let sheet = Sheet::new(
            &mut self.writer,
            &current.app,
            &current.choice,
            current.wanted,
        );
        let Some(index) = sheet.row_at(y) else {
            return;
        };
        match current.choice.click(index) {
            Verdict::Open => {}
            Verdict::Chosen(indexes) => self.finish(Some(indexes)),
            Verdict::Cancelled => self.finish(None),
        }
        self.dirty = true;
    }

    /// The user decided: the program that asked is told, and the window goes.
    fn finish(&mut self, chosen: Option<Vec<usize>>) {
        if let Some(current) = self.current.take() {
            current.answer.send(chosen);
        }
        self.dirty = true;
    }

    fn drop_if_withdrawn(&mut self) {
        if self
            .current
            .as_ref()
            .is_some_and(|current| current.withdrawn.is_withdrawn())
        {
            self.finish(None);
        }
    }

    pub fn configure(&mut self) {
        self.configured = true;
        self.dirty = true;
    }

    pub fn rescale(&mut self, said: i32) {
        self.scale = scale_of(said);
        self.dirty = true;
    }

    /// The compositor took the surface away: the user has not chosen anything.
    pub fn taken_away(&mut self) {
        self.surface = None;
        self.finish(None);
    }

    pub fn screen_gone(&mut self) {
        self.dirty = true;
    }

    fn draw_if_dirty(&mut self) {
        if std::mem::take(&mut self.dirty)
            && let Err(error) = self.draw()
        {
            eprintln!("xdg-desktop-portal-sysdeck: could not draw: {error}");
        }
    }

    fn draw(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(current) = &self.current else {
            // Dropping the surface takes it off the screen and gives the keyboard back.
            self.surface = None;
            return Ok(());
        };
        let mut sheet = Sheet::new(
            &mut self.writer,
            &current.app,
            &current.choice,
            current.wanted,
        );
        let height = sheet.height();
        let Some(surface) = &self.surface else {
            self.surface = Some(self.open(height));
            self.configured = false;
            return Ok(());
        };
        if !self.configured {
            return Ok(());
        }
        let scale = self.scale;
        let (wide, high) = (
            i32::try_from(WIDTH.saturating_mul(scale))?,
            i32::try_from(height.saturating_mul(scale))?,
        );
        let (buffer, canvas) =
            self.pool
                .create_buffer(wide, high, wide * 4, wl_shm::Format::Argb8888)?;
        sheet.draw(&mut self.writer, (canvas, scale), sysdeck_look::current());
        surface.set_size(WIDTH, height);
        let wl_surface = surface.wl_surface();
        wl_surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(wl_surface)?;
        wl_surface.damage_buffer(0, 0, wide, high);
        wl_surface.commit();
        Ok(())
    }

    /// With no anchor the compositor puts it in the middle.
    fn open(&self, height: u32) -> LayerSurface {
        let surface = self.layer_shell.create_layer_surface(
            &self.queue,
            self.compositor.create_surface(&self.queue),
            Layer::Overlay,
            Some("sysdeck-portal"),
            None,
        );
        surface.set_size(WIDTH, height);
        surface.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        surface.commit();
        surface
    }
}
