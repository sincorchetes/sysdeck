//! The Wayland side: the window is there only while something is being asked, in the middle of
//! the screen, over everything, and with the keyboard to itself.

use std::error::Error;

use sysdeck_canvas::{Writer, scale_of};
use sysdeck_client_toolkit::compositor::CompositorState;
use sysdeck_client_toolkit::output::OutputState;
use sysdeck_client_toolkit::reexports::calloop::EventLoop;
use sysdeck_client_toolkit::reexports::calloop::channel::Event;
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

use crate::paint::{Sheet, WIDTH};
use crate::{Channel, Content, Key};

mod events;

pub struct Screen<C: Content> {
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub seats: SeatState,
    pub shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    pool: SlotPool,
    writer: Writer,
    content: C,
    window: Option<LayerSurface>,
    configured: bool,
    /// The pixels drawn to each of the screen.
    scale: u32,
    queue: QueueHandle<Screen<C>>,
    dirty: bool,
    pub closed: bool,
}

/// Shows `content` on the screen while it has something to say, and gives it the events that
/// arrive in `events` and the keys that are pressed. Returns when the sender of `events` is
/// dropped: there is nothing left to show anything for.
pub fn run<C: Content>(content: C, events: Channel<C::Event>) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Screen<C>>(&connection)?;
    let handle = queue.handle();
    let mut looping: EventLoop<'static, Screen<C>> = EventLoop::try_new()?;
    let shm = Shm::bind(&globals, &handle)?;
    let mut screen = Screen {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        compositor: CompositorState::bind(&globals, &handle)?,
        layer_shell: LayerShell::bind(&globals, &handle)?,
        pool: SlotPool::new(4096, &shm)?,
        shm,
        writer: Writer::monospace(),
        content,
        window: None,
        configured: false,
        scale: 1,
        queue: handle,
        dirty: false,
        closed: false,
    };
    WaylandSource::new(connection, queue).insert(looping.handle())?;
    looping
        .handle()
        .insert_source(events, |event, _, screen| match event {
            Event::Msg(event) => screen.take(event),
            Event::Closed => screen.closed = true,
        })?;
    while !screen.closed {
        looping.dispatch(None, &mut screen)?;
        screen.draw_if_dirty();
    }
    Ok(())
}

impl<C: Content> Screen<C> {
    fn take(&mut self, event: C::Event) {
        self.dirty |= self.content.event(event);
    }

    pub fn press(&mut self, key: Key) {
        self.dirty |= self.content.key(key);
    }

    pub fn configure(&mut self) {
        self.configured = true;
        self.dirty = true;
    }

    pub fn rescale(&mut self, said: i32) {
        self.scale = scale_of(said);
        self.dirty = true;
    }

    pub fn taken_away(&mut self) {
        self.window = None;
    }

    pub fn screen_gone(&mut self) {
        self.dirty = true;
    }

    fn draw_if_dirty(&mut self) {
        if std::mem::take(&mut self.dirty)
            && let Err(error) = self.draw()
        {
            eprintln!("{}: could not draw: {error}", C::NAMESPACE);
        }
    }

    fn draw(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(lines) = self.content.lines() else {
            // Dropping the surface takes it off the screen and gives the keyboard back.
            self.window = None;
            return Ok(());
        };
        let mut sheet = Sheet::new(&mut self.writer, lines);
        let height = sheet.height();
        let Some(window) = &self.window else {
            self.window = Some(self.open(height));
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
        window.set_size(WIDTH, height);
        let surface = window.wl_surface();
        surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(surface)?;
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        Ok(())
    }

    /// With no anchor the compositor puts it in the middle.
    fn open(&self, height: u32) -> LayerSurface {
        let window = self.layer_shell.create_layer_surface(
            &self.queue,
            self.compositor.create_surface(&self.queue),
            Layer::Overlay,
            Some(C::NAMESPACE),
            None,
        );
        window.set_size(WIDTH, height);
        window.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        window.commit();
        window
    }
}
