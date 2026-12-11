//! The Wayland side: a strip at the top of the screen, redrawn only when what it says changed.

use std::error::Error;

use jiff::ZonedDateTime;
use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::reexports::calloop::channel::{self, Event};
use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::{
    EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction,
};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::Connection;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::wl_shm;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface,
};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::SlotPool;
use sysdeck_look::Watch;
use wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::ExtWorkspaceHandleV1;
use wayland_protocols::ext::workspace::v1::client::ext_workspace_manager_v1::ExtWorkspaceManagerV1;

use crate::battery::{self, Charge};
use crate::picture::{Button, HEIGHT, Painter, button_at};
use crate::status;
use crate::workspaces::Workspaces;

mod events;

/// The widest screen that is drawn: sizes come from the compositor.
const WIDEST: u32 = 16_384;

pub struct Bar {
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub seats: SeatState,
    pub shm: Shm,
    pool: SlotPool,
    painter: Painter,
    layer: LayerSurface,
    /// `None` until the compositor says how wide.
    width: Option<u32>,
    /// To ask for a workspace; `None` where the compositor lists none.
    manager: Option<ExtWorkspaceManagerV1>,
    pub workspaces: Workspaces<ExtWorkspaceHandleV1>,
    charge: Option<Charge>,
    words: String,
    dirty: bool,
    stop: LoopSignal,
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Bar>(&connection)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Bar> = EventLoop::try_new()?;

    let surface = CompositorState::bind(&globals, &handle)?.create_surface(&handle);
    let layer = LayerShell::bind(&globals, &handle)?.create_layer_surface(
        &handle,
        surface,
        Layer::Top,
        Some("sysdeck-bar"),
        None,
    );
    layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
    layer.set_size(0, HEIGHT);
    layer.set_exclusive_zone(i32::try_from(HEIGHT)?);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.commit();

    let shm = Shm::bind(&globals, &handle)?;
    let mut bar = Bar {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        pool: SlotPool::new(4096, &shm)?,
        shm,
        painter: Painter::new(sysdeck_look::current()),
        layer,
        width: None,
        manager: globals.bind(&handle, 1..=1, ()).ok(),
        workspaces: Workspaces::default(),
        charge: None,
        words: status::words(&ZonedDateTime::now(), None),
        dirty: false,
        stop: events.get_signal(),
    };

    WaylandSource::new(connection, queue).insert(events.handle())?;
    let first = Timer::from_duration(status::to_next_minute(&ZonedDateTime::now()));
    events.handle().insert_source(first, |_, _, bar| {
        bar.tell_time();
        TimeoutAction::ToDuration(status::to_next_minute(&ZonedDateTime::now()))
    })?;
    let (tell, charges) = channel::channel();
    events.handle().insert_source(charges, |event, _, bar| {
        if let Event::Msg(charge) = event {
            bar.charge = charge;
            bar.tell_time();
        }
    })?;
    battery::follow(tell);
    follow_colors(&events.handle())?;

    events.run(None, &mut bar, Bar::draw_if_dirty)?;
    Ok(())
}

/// Redraws when the user chooses other colors. With nothing to watch they stay as they were
/// at the start.
fn follow_colors(events: &LoopHandle<'static, Bar>) -> Result<(), Box<dyn Error>> {
    let watch = match Watch::of_user() {
        Ok(watch) => watch,
        Err(error) => {
            eprintln!("sysdeck-bar: the colors will not follow a change: {error}");
            return Ok(());
        }
    };
    let source = Generic::new(watch, Interest::READ, Mode::Level);
    events.insert_source(source, |_, watch, bar| {
        if let Some(colors) = watch.changed() {
            bar.painter.colors = colors;
            bar.changed();
        }
        Ok(PostAction::Continue)
    })?;
    Ok(())
}

impl Bar {
    /// Writes the words again, and redraws if they are others.
    fn tell_time(&mut self) {
        let words = status::words(&ZonedDateTime::now(), self.charge);
        self.dirty |= words != self.words;
        self.words = words;
    }

    pub fn changed(&mut self) {
        self.dirty = true;
    }

    pub fn resize(&mut self, width: u32) {
        self.width = Some(width.clamp(1, WIDEST));
        self.dirty = true;
    }

    pub fn close(&self) {
        self.stop.stop();
    }

    /// A click at `x` shows the workspace of the button there.
    pub fn click(&self, x: f64) {
        let Some(manager) = &self.manager else {
            return;
        };
        let at = button_at(x, self.workspaces.shown().count());
        if let Some(workspace) = at.and_then(|at| self.workspaces.shown().nth(at)) {
            workspace.key.activate();
            manager.commit();
        }
    }

    fn draw_if_dirty(&mut self) {
        let Some(width) = self.width.filter(|_| self.dirty) else {
            return;
        };
        self.dirty = false;
        if let Err(error) = self.draw(width) {
            eprintln!("sysdeck-bar: could not draw: {error}");
        }
    }

    fn draw(&mut self, width: u32) -> Result<(), Box<dyn Error>> {
        let (wide, high) = (i32::try_from(width)?, i32::try_from(HEIGHT)?);
        let stride = wide.checked_mul(4).ok_or("too wide")?;
        let (buffer, canvas) =
            self.pool
                .create_buffer(wide, high, stride, wl_shm::Format::Argb8888)?;
        let buttons: Vec<_> = self
            .workspaces
            .shown()
            .map(|workspace| Button {
                name: &workspace.name,
                active: workspace.active,
            })
            .collect();
        self.painter.paint(canvas, width, &buttons, &self.words);
        let surface = self.layer.wl_surface();
        buffer.attach_to(surface)?;
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        Ok(())
    }
}
