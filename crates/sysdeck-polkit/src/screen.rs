//! The Wayland side: the window is there only while something is being asked, in the middle of
//! the screen, over everything, and with the keyboard to itself.

use std::error::Error;
use std::thread;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop::channel::{self, Event, Sender};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::wl_shm;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    KeyboardInteractivity, Layer, LayerShell, LayerSurface,
};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::SlotPool;
use sysdeck_auth::prompt::{Key, Prompt};
use sysdeck_auth::{Ask, SystemHelper, polkit_locale, serve_session};
use sysdeck_canvas::{Writer, scale_of};

use crate::paint::{Sheet, WIDTH};

mod events;

pub struct Screen {
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub seats: SeatState,
    pub shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    pool: SlotPool,
    writer: Writer,
    prompt: Prompt,
    window: Option<LayerSurface>,
    configured: bool,
    /// The pixels drawn to each of the screen.
    scale: u32,
    queue: QueueHandle<Screen>,
    dirty: bool,
    pub closed: bool,
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let session = std::env::var("XDG_SESSION_ID").map_err(|_| "no session of logind")?;
    let (tell, asks) = channel::channel();
    listen(session, tell);

    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Screen>(&connection)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Screen> = EventLoop::try_new()?;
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
        prompt: Prompt::default(),
        window: None,
        configured: false,
        scale: 1,
        queue: handle,
        dirty: false,
        closed: false,
    };
    WaylandSource::new(connection, queue).insert(events.handle())?;
    events.handle().insert_source(asks, |event, _, screen| {
        match event {
            Event::Msg(ask) => screen.take(ask),
            // The agent is gone: there is nothing left to show anything for.
            Event::Closed => screen.closed = true,
        }
    })?;
    while !screen.closed {
        events.dispatch(None, &mut screen)?;
        screen.draw_if_dirty();
    }
    Ok(())
}

/// The agent, on threads of its own: what it asks comes to the screen. The channel closes if
/// it cannot be registered or the bus goes.
fn listen(session: String, tell: Sender<Ask>) {
    thread::spawn(move || {
        let served = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| runtime.block_on(forward(&session, &tell)));
        if let Err(error) = served {
            eprintln!("sysdeck-polkit: {error}");
        }
    });
}

async fn forward(session: &str, tell: &Sender<Ask>) -> Result<(), String> {
    let system = zbus::Connection::system()
        .await
        .map_err(|error| error.to_string())?;
    let locale = polkit_locale(sys_locale::get_locale().as_deref());
    let mut asks = serve_session(&system, SystemHelper::default(), &locale, session)
        .await
        .map_err(|error| format!("{error:?}"))?;
    while let Some(ask) = asks.recv().await {
        if tell.send(ask).is_err() {
            break;
        }
    }
    Ok(())
}

impl Screen {
    fn take(&mut self, ask: Ask) {
        self.prompt.apply(ask);
        self.dirty = true;
    }

    pub fn press(&mut self, key: Key) {
        self.dirty |= self.prompt.handle_key(key);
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
            eprintln!("sysdeck-polkit: could not draw: {error}");
        }
    }

    fn draw(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(request) = self.prompt.request() else {
            // Dropping the surface takes it off the screen and gives the keyboard back.
            self.window = None;
            return Ok(());
        };
        let mut sheet = Sheet::new(&mut self.writer, request);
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
            Some("sysdeck-polkit"),
            None,
        );
        window.set_size(WIDTH, height);
        window.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        window.commit();
        window
    }
}
