//! The Wayland side: the window is there only while something is being asked, in the middle of
//! the screen, over everything, and with the keyboard to itself.

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use sysdeck_canvas::{Writer, scale_of};
use sysdeck_wayland::compositor::CompositorState;
use sysdeck_wayland::layer_shell::{KeyboardInteractivity, Layer, LayerShellState, LayerSurface};
use sysdeck_wayland::output::OutputState;
use sysdeck_wayland::reexports::calloop::EventLoop;
use sysdeck_wayland::reexports::calloop::channel::Event;
use sysdeck_wayland::reexports::calloop_wayland_source::WaylandSource;
use sysdeck_wayland::reexports::wayland_client::globals::registry_queue_init;
use sysdeck_wayland::reexports::wayland_client::{Connection, QueueHandle};
use sysdeck_wayland::seat::keyboard::{Keyboard, Keyboards};
use sysdeck_wayland::seat::{Seat, SeatState};
use sysdeck_wayland::shm::{PixelFormat, Pool, ShmState};

use crate::paint::{Sheet, WIDTH};
use crate::{Channel, Content, Key, Role};

mod events;

/// What the screen asks of the content, without the type of its events: the window is the same
/// for every content, so the code that talks to the compositor is not made again for each one.
trait Shown {
    fn key(&mut self, key: Key) -> bool;
    fn lines(&self) -> Option<Vec<(String, Role)>>;
}

impl<C: Content> Shown for C {
    fn key(&mut self, key: Key) -> bool {
        Content::key(self, key)
    }

    fn lines(&self) -> Option<Vec<(String, Role)>> {
        Content::lines(self)
    }
}

pub struct Screen {
    pub outputs: OutputState,
    pub seats: SeatState,
    /// The keymaps and the state of the keyboards, which are not for another thread.
    pub keyboards: Keyboards,
    /// The keyboard of each seat that has one; dropping one lets it go.
    keyboard_of: Vec<(Seat, Keyboard)>,
    compositor: CompositorState,
    layer_shell: LayerShellState,
    pool: Pool,
    writer: Writer,
    /// Shared with the closure that brings the events of the content. One thread runs both, and each
    /// borrows it only for one call that does not call back, so a borrow is never taken twice.
    content: Rc<RefCell<dyn Shown>>,
    namespace: &'static str,
    window: Option<LayerSurface>,
    configured: bool,
    /// The pixels drawn to each of the screen.
    scale: u32,
    queue: QueueHandle<Screen>,
    dirty: bool,
    pub closed: bool,
}

/// Shows `content` on the screen while it has something to say, and gives it the events that
/// arrive in `events` and the keys that are pressed. Returns when the sender of `events` is
/// dropped: there is nothing left to show anything for.
pub fn run<C: Content>(content: C, events: Channel<C::Event>) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Screen>(&connection)?;
    let handle = queue.handle();
    let mut looping: EventLoop<'static, Screen> = EventLoop::try_new()?;
    let shm = ShmState::bind(&globals, &handle)?;
    let content = Rc::new(RefCell::new(content));
    let shown: Rc<RefCell<dyn Shown>> = content.clone();
    let mut screen = Screen {
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        keyboards: Keyboards::new(),
        keyboard_of: Vec::new(),
        compositor: CompositorState::bind(&globals, &handle)?,
        layer_shell: LayerShellState::bind(&globals, &handle)?,
        pool: shm.pool(4096, &handle)?,
        writer: Writer::monospace(),
        content: shown,
        namespace: C::NAMESPACE,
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
        .insert_source(events, move |event, _, screen| match event {
            Event::Msg(event) => {
                let changed = content.borrow_mut().event(event);
                screen.dirty |= changed;
            }
            Event::Closed => screen.closed = true,
        })?;
    while !screen.closed {
        looping.dispatch(None, &mut screen)?;
        screen.draw_if_dirty();
    }
    Ok(())
}

impl Screen {
    pub fn press(&mut self, key: Key) {
        let changed = self.content.borrow_mut().key(key);
        self.dirty |= changed;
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

    fn has_keyboard(&self, seat: &Seat) -> bool {
        self.keyboard_of.iter().any(|(owner, _)| owner == seat)
    }

    fn draw_if_dirty(&mut self) {
        if std::mem::take(&mut self.dirty)
            && let Err(error) = self.draw()
        {
            eprintln!("{}: could not draw: {error}", self.namespace);
        }
    }

    fn draw(&mut self) -> Result<(), Box<dyn Error>> {
        let lines = self.content.borrow().lines();
        let Some(lines) = lines else {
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
        let mut canvas = self
            .pool
            .canvas(wide, high, wide * 4, PixelFormat::Argb8888)?;
        sheet.draw(
            &mut self.writer,
            (canvas.pixels_mut(), scale),
            sysdeck_look::current(),
        );
        let buffer = self.pool.submit(canvas, &self.queue)?;
        window.set_size(WIDTH, height);
        let surface = window.wl_surface();
        surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(surface);
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        Ok(())
    }

    /// With no anchor the compositor puts it in the middle.
    fn open(&self, height: u32) -> LayerSurface {
        let window = self.layer_shell.create(
            self.compositor.create_surface(&self.queue),
            None,
            Layer::Overlay,
            self.namespace,
            (),
            &self.queue,
        );
        window.set_size(WIDTH, height);
        window.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        window.commit();
        window
    }
}
