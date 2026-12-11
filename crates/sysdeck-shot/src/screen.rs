//! The Wayland side of choosing an area: the frozen picture over the whole screen, to drag on.

use std::error::Error;

use rust_i18n::t;
use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::wl_shm;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface,
};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::SlotPool;
use sysdeck_canvas::{Canvas, Writer, color};
use sysdeck_look::Rgb;

use crate::image::{Area, Image};
use crate::select::{Selection, paint, pixel};

mod events;

pub struct Chooser {
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub seats: SeatState,
    pub shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    writer: Writer,
    image: Image,
    selection: Selection,
    configured: bool,
    /// A frame is waiting to be shown: the next is drawn after it, not for every motion.
    waiting: bool,
    dirty: bool,
    queue: QueueHandle<Chooser>,
    /// `Some` once chosen or given up.
    done: Option<Option<Area>>,
}

/// Shows the picture and waits. `None` if the user gave up.
pub fn choose(image: &Image) -> Result<Option<Area>, Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut events) = registry_queue_init::<Chooser>(&connection)?;
    let queue = events.handle();
    let surface = CompositorState::bind(&globals, &queue)?.create_surface(&queue);
    let layer = LayerShell::bind(&globals, &queue)?.create_layer_surface(
        &queue,
        surface,
        Layer::Overlay,
        Some("sysdeck-shot"),
        None,
    );
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    // Over the bar too, which keeps its strip from others.
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();
    let shm = Shm::bind(&globals, &queue)?;
    let mut chooser = Chooser {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &queue),
        seats: SeatState::new(&globals, &queue),
        pool: SlotPool::new(image.pixels.len(), &shm)?,
        shm,
        layer,
        writer: Writer::new(),
        image: image.clone(),
        selection: Selection::default(),
        configured: false,
        waiting: false,
        dirty: false,
        queue,
        done: None,
    };
    loop {
        if let Some(done) = chooser.done {
            return Ok(done);
        }
        events.blocking_dispatch(&mut chooser)?;
        chooser.draw_if_dirty()?;
    }
}

impl Chooser {
    pub fn configure(&mut self) {
        self.configured = true;
        self.dirty = true;
    }

    pub fn shown(&mut self) {
        self.waiting = false;
    }

    pub fn press(&mut self, at: (f64, f64)) {
        self.selection.press(pixel(at, &self.image));
        self.dirty = true;
    }

    pub fn motion(&mut self, at: (f64, f64)) {
        let at = pixel(at, &self.image);
        self.dirty |= self.selection.drag(at);
    }

    pub fn release(&mut self) {
        match self.selection.release() {
            Some(area) => self.done = Some(Some(area)),
            None => self.dirty = true,
        }
    }

    /// `Enter` keeps everything and `Esc` nothing.
    pub fn end(&mut self, keep: bool) {
        self.done = Some(keep.then(|| self.image.whole()));
    }

    fn draw_if_dirty(&mut self) -> Result<(), Box<dyn Error>> {
        if !self.dirty || !self.configured || self.waiting {
            return Ok(());
        }
        self.dirty = false;
        let (wide, high) = (
            i32::try_from(self.image.width)?,
            i32::try_from(self.image.height)?,
        );
        let (buffer, canvas) =
            self.pool
                .create_buffer(wide, high, wide * 4, wl_shm::Format::Argb8888)?;
        let colors = sysdeck_look::current();
        let Rgb(red, green, blue) = colors.accent;
        let chosen = self.selection.area();
        paint(canvas, &self.image, chosen, [red, green, blue]);
        if chosen.is_none() {
            let mut line = self.writer.line(&t!("shot.hint"), 16.0);
            let left = ((self.image.width as f32 - line.width()) / 2.0).max(0.0) as i32;
            let mut over = Canvas::new(canvas, self.image.width);
            let width = line.width().ceil() as i32;
            over.rectangle(left - 12, 36, width + 24, 34, color(colors.surface));
            self.writer
                .draw(&mut over, &mut line, left, 42, color(colors.text));
        }
        let surface = self.layer.wl_surface();
        surface.frame(&self.queue, surface.clone());
        buffer.attach_to(surface)?;
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        self.waiting = true;
        Ok(())
    }
}
