//! The Wayland side: a surface at the top right for the pile and one at the bottom for the
//! passing notice, each only while there is something in it.

use std::error::Error;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use futures_lite::future::block_on;
use sysdeck_canvas::{Writer, scale_of};
use sysdeck_wayland::activation::ActivationState;
use sysdeck_wayland::compositor::CompositorState;
use sysdeck_wayland::layer_shell::{Anchor, Layer, LayerShellState, LayerSurface};
use sysdeck_wayland::output::OutputState;
use sysdeck_wayland::reexports::calloop::EventLoop;
use sysdeck_wayland::reexports::calloop::channel::{self, Event};
use sysdeck_wayland::reexports::calloop_wayland_source::WaylandSource;
use sysdeck_wayland::reexports::wayland_client::globals::registry_queue_init;
use sysdeck_wayland::reexports::wayland_client::protocol::wl_surface;
use sysdeck_wayland::reexports::wayland_client::{Connection, QueueHandle};
use sysdeck_wayland::seat::{Pointer, Seat, SeatState};
use sysdeck_wayland::shm::{PixelFormat, Pool, ShmState};

use crate::bus::{self, Outcome, Request};
use crate::paint::{self, Sheet, WIDTH};
use crate::songs;
use crate::store::{Store, Why};
use sysdeck_look::Colors as Look;

mod activation;
mod events;

/// From the edges of the screen.
const MARGIN: i32 = 10;
/// How far over the bottom the passing notice is.
const OVER_BOTTOM: i32 = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Pile,
    Passing,
}

pub struct Surface {
    place: Place,
    layer: LayerSurface,
    configured: bool,
    /// The pixels drawn to each of the screen.
    scale: u32,
}

pub struct Screen {
    pub outputs: OutputState,
    pub seats: SeatState,
    /// The pointer of each seat that has one; dropping one lets it go.
    pointers: Vec<(Seat, Pointer)>,
    compositor: CompositorState,
    layer_shell: LayerShellState,
    pool: Pool,
    writer: Writer,
    store: Store,
    surfaces: Vec<Surface>,
    /// Where each box of the pile is, and whose it is.
    shown: Vec<((u32, u32), u32, bool)>,
    outcomes: mpsc::Sender<Outcome>,
    activation: Option<ActivationState>,
    queue: QueueHandle<Screen>,
    dirty: bool,
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let session = block_on(sysdeck_serving::session())?;
    let (tell, requests) = channel::channel();
    let owners = Arc::default();
    block_on(bus::serve(&session, tell.clone(), Arc::clone(&owners)))?;
    let (outcomes, told) = mpsc::channel();
    bus::report(session.clone(), told, owners);
    songs::follow(session, tell);

    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Screen>(&connection)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Screen> = EventLoop::try_new()?;
    let shm = ShmState::bind(&globals, &handle)?;
    let mut screen = Screen {
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        pointers: Vec::new(),
        compositor: CompositorState::bind(&globals, &handle)?,
        layer_shell: LayerShellState::bind(&globals, &handle)?,
        pool: shm.pool(4096, &handle)?,
        writer: Writer::monospace(),
        store: Store::default(),
        surfaces: Vec::new(),
        shown: Vec::new(),
        outcomes,
        activation: ActivationState::bind(&globals, &handle).ok(),
        queue: handle,
        dirty: false,
    };
    WaylandSource::new(connection, queue).insert(events.handle())?;
    events
        .handle()
        .insert_source(requests, |event, _, screen| {
            if let Event::Msg(request) = event {
                screen.take(request);
            }
        })?;
    // Only the compositor going ends it, which is an error of the connection.
    loop {
        // Nothing wakes us but a message or the time of the next notice to go.
        let wait = screen
            .store
            .next_deadline()
            .map(|due| due.saturating_duration_since(Instant::now()));
        events.dispatch(wait, &mut screen)?;
        screen.expire();
        screen.draw_if_dirty();
    }
}

impl Screen {
    fn take(&mut self, request: Request) {
        match request {
            Request::Show(id, notice) => {
                for old in self.store.add(id, *notice, Instant::now()) {
                    self.tell(Outcome::Closed(old, Why::Expired));
                }
                self.dirty = true;
            }
            Request::Close(id) => {
                if self.store.remove(id) {
                    self.tell(Outcome::Closed(id, Why::Closed));
                    self.dirty = true;
                }
            }
        }
    }

    fn expire(&mut self) {
        for id in self.store.expire(Instant::now()) {
            self.tell(Outcome::Closed(id, Why::Expired));
            self.dirty = true;
        }
    }

    fn tell(&self, outcome: Outcome) {
        // Only fails with the bus gone, and the programs with it.
        let _ = self.outcomes.send(outcome);
    }

    fn has_pointer(&self, seat: &Seat) -> bool {
        self.pointers.iter().any(|(owner, _)| owner == seat)
    }

    pub fn configured(&mut self, place: Place) {
        let found = self.surfaces.iter_mut().find(|s| s.place == place);
        if let Some(surface) = found {
            surface.configured = true;
            self.dirty = true;
        }
    }

    pub fn rescale(&mut self, surface: &wl_surface::WlSurface, said: i32) {
        let ours = self
            .surfaces
            .iter_mut()
            .find(|s| s.layer.wl_surface() == surface);
        if let Some(ours) = ours {
            ours.scale = scale_of(said);
            self.dirty = true;
        }
    }

    pub fn taken_away(&mut self, place: Place) {
        self.surfaces.retain(|s| s.place != place);
    }

    pub fn screen_gone(&mut self) {
        self.dirty = true;
    }

    fn draw_if_dirty(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let look = sysdeck_look::current();
        for place in [Place::Pile, Place::Passing] {
            if let Err(error) = self.draw(place, look) {
                eprintln!("sysdeck-notifyd: could not draw: {error}");
            }
        }
    }

    fn draw(&mut self, place: Place, look: Look) -> Result<(), Box<dyn Error>> {
        let writer = &mut self.writer;
        let (mut sheets, whose): (Vec<Sheet>, Vec<(u32, bool)>) = match place {
            Place::Pile => self
                .store
                .visible()
                .map(|(id, n)| (Sheet::new(writer, look, n), (id, n.clickable)))
                .unzip(),
            Place::Passing => {
                let sheet = self.store.passing().map(|n| Sheet::new(writer, look, n));
                (sheet.into_iter().collect(), Vec::new())
            }
        };
        if sheets.is_empty() {
            // Dropping a surface takes it off the screen.
            self.surfaces.retain(|s| s.place != place);
            if place == Place::Pile {
                self.shown.clear();
            }
            return Ok(());
        }
        let height = paint::height(&sheets);
        let Some(at) = self.surfaces.iter().position(|s| s.place == place) else {
            let surface = self.open(place, height)?;
            self.surfaces.push(surface);
            return Ok(());
        };
        let Some(surface) = self.surfaces.get(at).filter(|s| s.configured) else {
            return Ok(());
        };
        let scale = surface.scale;
        let (wide, high) = (
            i32::try_from(WIDTH.saturating_mul(scale))?,
            i32::try_from(height.saturating_mul(scale))?,
        );
        let mut canvas = self
            .pool
            .canvas(wide, high, wide * 4, PixelFormat::Argb8888)?;
        let spans = paint::draw(
            &mut self.writer,
            (canvas.pixels_mut(), scale),
            look,
            &mut sheets,
        );
        let buffer = self.pool.submit(canvas, &self.queue)?;
        surface.layer.set_size(WIDTH, height);
        let below = surface.layer.wl_surface();
        below.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(below);
        below.damage_buffer(0, 0, wide, high);
        below.commit();
        if place == Place::Pile {
            let boxes = spans.into_iter().zip(whose);
            self.shown = boxes.map(|(span, (id, c))| (span, id, c)).collect();
        }
        Ok(())
    }

    fn open(&mut self, place: Place, height: u32) -> Result<Surface, Box<dyn Error>> {
        // The passing one shows over a window that fills the screen; the pile does not.
        let (layer, anchor) = match place {
            Place::Pile => (Layer::Top, Anchor::Top | Anchor::Right),
            Place::Passing => (Layer::Overlay, Anchor::Bottom),
        };
        let layer = self.layer_shell.create(
            self.compositor.create_surface(&self.queue),
            None,
            layer,
            "sysdeck-notifications",
            place,
            &self.queue,
        );
        layer.set_anchor(anchor);
        layer.set_size(WIDTH, height);
        layer.set_margin(MARGIN, MARGIN, OVER_BOTTOM, MARGIN);
        if place == Place::Passing {
            // It is only to be seen: a click goes to what is under it.
            let nowhere = self.compositor.create_region(&self.queue);
            layer.set_input_region(Some(&nowhere));
        }
        layer.commit();
        Ok(Surface {
            place,
            layer,
            configured: false,
            scale: 1,
        })
    }
}
