//! The Wayland side: a surface at the top right for the pile and one at the bottom for the
//! passing notice, each only while there is something in it.

use std::error::Error;
use std::sync::mpsc;
use std::time::Instant;

use futures_lite::future::block_on;
use smithay_client_toolkit::compositor::{CompositorState, Region};
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop::channel::{self, Event};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::{wl_shm, wl_surface};
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{Anchor, Layer, LayerShell, LayerSurface};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::SlotPool;
use sysdeck_canvas::{Writer, scale_of};

use crate::bus::{self, Outcome, Request};
use crate::paint::{self, Sheet, WIDTH};
use crate::songs;
use crate::store::{Store, Why};
use sysdeck_look::Colors as Look;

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
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub seats: SeatState,
    pub shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    pool: SlotPool,
    writer: Writer,
    store: Store,
    surfaces: Vec<Surface>,
    /// Where each box of the pile is, and whose it is.
    shown: Vec<((u32, u32), u32, bool)>,
    outcomes: mpsc::Sender<Outcome>,
    queue: QueueHandle<Screen>,
    dirty: bool,
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let session = block_on(zbus::Connection::session())?;
    let (tell, requests) = channel::channel();
    block_on(bus::serve(&session, tell.clone()))?;
    let (outcomes, told) = mpsc::channel();
    bus::report(session.clone(), told);
    songs::follow(session, tell);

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
        store: Store::default(),
        surfaces: Vec::new(),
        shown: Vec::new(),
        outcomes,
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

    /// A click at `y` on the pile closes the box there.
    pub fn click(&mut self, surface: &wl_surface::WlSurface, y: f64) {
        let pile = self
            .surfaces
            .iter()
            .any(|s| s.place == Place::Pile && s.layer.wl_surface() == surface);
        let spans: Vec<_> = self.shown.iter().map(|(span, ..)| *span).collect();
        let found = paint::at(&spans, y).filter(|_| pile);
        let Some(&(_, id, clickable)) = found.and_then(|at| self.shown.get(at)) else {
            return;
        };
        if self.store.remove(id) {
            if clickable {
                self.tell(Outcome::Clicked(id));
            }
            self.tell(Outcome::Closed(id, Why::Dismissed));
            self.dirty = true;
        }
    }

    pub fn configured(&mut self, layer: &LayerSurface) {
        let found = self.surfaces.iter_mut().find(|s| s.layer == *layer);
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

    pub fn taken_away(&mut self, layer: &LayerSurface) {
        self.surfaces.retain(|s| s.layer != *layer);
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
        let (buffer, canvas) =
            self.pool
                .create_buffer(wide, high, wide * 4, wl_shm::Format::Argb8888)?;
        let spans = paint::draw(&mut self.writer, (canvas, scale), look, &mut sheets);
        surface.layer.set_size(WIDTH, height);
        let below = surface.layer.wl_surface();
        below.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(below)?;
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
            Place::Pile => (Layer::Top, Anchor::TOP | Anchor::RIGHT),
            Place::Passing => (Layer::Overlay, Anchor::BOTTOM),
        };
        let layer = self.layer_shell.create_layer_surface(
            &self.queue,
            self.compositor.create_surface(&self.queue),
            layer,
            Some("sysdeck-notifications"),
            None,
        );
        layer.set_anchor(anchor);
        layer.set_size(WIDTH, height);
        layer.set_margin(MARGIN, MARGIN, OVER_BOTTOM, MARGIN);
        if place == Place::Passing {
            // It is only to be seen: a click goes to what is under it.
            let nowhere = Region::new(&self.compositor)?;
            layer.set_input_region(Some(nowhere.wl_region()));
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
