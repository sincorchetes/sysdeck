//! The Wayland side of choosing an area: the frozen picture over the whole screen, to drag on.

use std::error::Error;

use rust_i18n::t;
use sysdeck_canvas::{Canvas, Writer, color};
use sysdeck_look::Rgb;
use sysdeck_wayland::compositor::{CompositorState, request_frame};
use sysdeck_wayland::layer_shell::{
    Anchor, KeyboardInteractivity, Layer, LayerShellState, LayerSurface,
};
use sysdeck_wayland::output::OutputState;
use sysdeck_wayland::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use sysdeck_wayland::reexports::protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use sysdeck_wayland::reexports::wayland_client::globals::registry_queue_init;
use sysdeck_wayland::reexports::wayland_client::{Connection, QueueHandle};
use sysdeck_wayland::seat::keyboard::{Keyboard, Keyboards};
use sysdeck_wayland::seat::{Pointer, Seat, SeatState};
use sysdeck_wayland::shm::{PixelFormat, Pool, ShmState};

use crate::image::{Area, Image};
use crate::select::{Selection, paint, pixel};

mod events;

pub struct Chooser {
    pub outputs: OutputState,
    pub seats: SeatState,
    /// The keymaps and the state of the keyboards.
    pub keyboards: Keyboards,
    /// The keyboard and the pointer of each seat that has one; dropping one lets it go.
    keyboard_of: Vec<(Seat, Keyboard)>,
    pointer_of: Vec<(Seat, Pointer)>,
    pool: Pool,
    layer: LayerSurface,
    writer: Writer,
    image: Image,
    /// Shows the picture, which has the pixels of the screen, over a surface that on a screen
    /// with a scale is smaller than that.
    viewport: WpViewport,
    /// The pixels of the picture to each point of the surface.
    ratio: f64,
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
    let layer = LayerShellState::bind(&globals, &queue)?.create(
        surface,
        None,
        Layer::Overlay,
        "sysdeck-shot",
        (),
        &queue,
    );
    layer.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
    // Over the bar too, which keeps its strip from others.
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();
    let viewporter: WpViewporter = globals.bind(&queue, 1..=1, ())?;
    let viewport = viewporter.get_viewport(layer.wl_surface(), &queue, ());
    let shm = ShmState::bind(&globals, &queue)?;
    let mut chooser = Chooser {
        outputs: OutputState::new(&globals, &queue),
        seats: SeatState::new(&globals, &queue),
        keyboards: Keyboards::new(),
        keyboard_of: Vec::new(),
        pointer_of: Vec::new(),
        pool: shm.pool(image.pixels.len(), &queue)?,
        layer,
        writer: Writer::new(),
        image: image.clone(),
        viewport,
        ratio: 1.0,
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
    pub fn configure(&mut self, (width, height): (u32, u32)) {
        if let (Ok(wide), Ok(high)) = (i32::try_from(width), i32::try_from(height))
            && wide > 0
            && high > 0
        {
            self.viewport.set_destination(wide, high);
            self.ratio = f64::from(self.image.width) / f64::from(width);
        }
        self.configured = true;
        self.dirty = true;
    }

    pub fn shown(&mut self) {
        self.waiting = false;
    }

    pub fn press(&mut self, at: (f64, f64)) {
        self.selection.press(self.picture_pixel(at));
        self.dirty = true;
    }

    pub fn motion(&mut self, at: (f64, f64)) {
        let at = self.picture_pixel(at);
        self.dirty |= self.selection.drag(at);
    }

    /// The pixel of the picture under a point of the surface.
    fn picture_pixel(&self, (x, y): (f64, f64)) -> (u32, u32) {
        pixel((x * self.ratio, y * self.ratio), &self.image)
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
        let mut pixels = self
            .pool
            .canvas(wide, high, wide * 4, PixelFormat::Argb8888)?;
        let colors = sysdeck_look::current();
        let Rgb(red, green, blue) = colors.accent;
        let chosen = self.selection.area();
        let bytes = pixels.pixels_mut();
        paint(bytes, &self.image, chosen, [red, green, blue]);
        if chosen.is_none() {
            // The hint is drawn into the picture, so it is as large as the screen needs.
            let ratio = self.ratio as f32;
            let sized = |points: f32| (points * ratio).round() as i32;
            let line = self.writer.line(&t!("shot.hint"), 16.0 * ratio);
            let left = ((self.image.width as f32 - line.width()) / 2.0).max(0.0) as i32;
            let mut over = Canvas::new(bytes, self.image.width);
            let width = line.width().ceil() as i32;
            over.rectangle(
                left - sized(12.0),
                sized(36.0),
                width + sized(24.0),
                sized(34.0),
                color(colors.surface),
            );
            self.writer
                .draw(&mut over, &line, left, sized(42.0), color(colors.text));
        }
        let buffer = self.pool.submit(pixels, &self.queue)?;
        let surface = self.layer.wl_surface();
        request_frame(surface, &self.queue);
        buffer.attach_to(surface);
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        self.waiting = true;
        Ok(())
    }
}
