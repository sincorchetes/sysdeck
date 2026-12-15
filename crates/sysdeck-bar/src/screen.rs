//! The Wayland side: a strip at the top of the screen, redrawn only when what it says changed.

use std::error::Error;

use jiff::ZonedDateTime;
use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::reexports::calloop::channel::{self, Event};
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::{EventLoop, LoopHandle};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::{wl_output, wl_shm, wl_surface};
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface,
};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::SlotPool;
use sysdeck_canvas::{Canvas, scale_of};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1;
use wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::ExtWorkspaceHandleV1;
use wayland_protocols::ext::workspace::v1::client::ext_workspace_manager_v1::ExtWorkspaceManagerV1;

use crate::battery::{self, Charge};
use crate::capturing::{self, Capture};
use crate::picture::{Button, HEIGHT, Painter, Said};
use crate::playing;
use crate::status;
use crate::tray::{self, Tray};
use crate::workspaces::Groups;

mod clicks;
mod colors;
mod events;
mod keys;
mod popup;
mod tip;
mod workspace_events;

/// The widest screen that is drawn: sizes come from the compositor.
const WIDEST: u32 = 16_384;
/// The most screens with a strip.
const SCREENS: usize = 8;

pub struct Bar {
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub seats: SeatState,
    pub shm: Shm,
    pool: SlotPool,
    painter: Painter,
    compositor: CompositorState,
    layer_shell: LayerShell,
    queue: QueueHandle<Bar>,
    /// One for each screen.
    strips: Vec<Strip>,
    /// To ask for a workspace; `None` where the compositor lists none.
    manager: Option<ExtWorkspaceManagerV1>,
    pub workspaces: Groups<ExtWorkspaceHandleV1, ExtWorkspaceGroupHandleV1, wl_output::WlOutput>,
    charge: Option<Charge>,
    /// What is playing, if anything.
    song: Option<String>,
    /// A program is seeing the screen.
    capturing: Capture,
    /// The apps that keep an icon in the bar, and the bus to ask them to act; no bus, no tray.
    tray: Tray,
    bus: Option<zbus::Connection>,
    /// The menu of an app of the tray, being asked for or shown.
    menu: popup::Menus,
    /// The tooltip of the icon the pointer rests on.
    tip: tip::Tip,
    /// To go on with a key that is held down.
    events: LoopHandle<'static, Bar>,
    words: String,
    dirty: bool,
}

struct Strip {
    output: wl_output::WlOutput,
    layer: LayerSurface,
    /// `None` until the compositor says how wide.
    width: Option<u32>,
    /// The pixels drawn to each of the screen.
    scale: u32,
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Bar>(&connection)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Bar> = EventLoop::try_new()?;

    let (tell_menus, fetched) = channel::channel();
    let shm = Shm::bind(&globals, &handle)?;
    let mut bar = Bar {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        pool: SlotPool::new(4096, &shm)?,
        shm,
        painter: Painter::new(sysdeck_look::current()),
        compositor: CompositorState::bind(&globals, &handle)?,
        layer_shell: LayerShell::bind(&globals, &handle)?,
        queue: handle.clone(),
        strips: Vec::new(),
        manager: globals.bind(&handle, 1..=1, ()).ok(),
        workspaces: Groups::default(),
        charge: None,
        song: None,
        capturing: Capture::default(),
        tray: Tray::default(),
        bus: None,
        menu: popup::Menus::new(tell_menus),
        tip: tip::Tip::default(),
        events: events.handle(),
        words: status::words(&ZonedDateTime::now(), None),
        dirty: false,
    };

    (bar.painter.overlay_percent, bar.painter.position) = colors::tray_look();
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
    let (tell, songs) = channel::channel();
    events.handle().insert_source(songs, |event, _, bar| {
        if let Event::Msg(song) = event {
            bar.song = song;
            bar.changed();
        }
    })?;
    playing::follow(tell);
    let (tell, items) = channel::channel();
    events.handle().insert_source(items, |event, _, bar| {
        if let Event::Msg(event) = event {
            bar.tray.apply(event);
            bar.changed();
        }
    })?;
    bar.bus = tray::follow(tell);
    colors::follow(&events.handle())?;
    popup::follow(&events.handle(), fetched)?;
    capturing::follow(&events.handle(), &mut bar)?;

    events.run(None, &mut bar, Bar::draw_if_dirty)?;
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

    /// A program starts or stops seeing the screen.
    pub fn seen(&mut self, seen: bool, paused: bool) {
        let seen = Capture::of(seen, paused);
        self.dirty |= seen != self.capturing;
        self.capturing = seen;
    }

    /// A screen is there: it gets a strip of its own.
    pub fn cover(&mut self, output: wl_output::WlOutput) {
        if self.strips.len() >= SCREENS || self.strips.iter().any(|s| s.output == output) {
            return;
        }
        let layer = self.layer_shell.create_layer_surface(
            &self.queue,
            self.compositor.create_surface(&self.queue),
            Layer::Top,
            Some("sysdeck-bar"),
            Some(&output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, HEIGHT);
        layer.set_exclusive_zone(i32::try_from(HEIGHT).unwrap_or(0));
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();
        self.strips.push(Strip {
            output,
            layer,
            width: None,
            scale: 1,
        });
    }

    pub fn uncover(&mut self, output: &wl_output::WlOutput) {
        self.strips.retain(|s| s.output != *output);
    }

    pub fn taken_away(&mut self, layer: &LayerSurface) {
        self.strips.retain(|s| s.layer != *layer);
    }

    pub fn rescale(&mut self, surface: &wl_surface::WlSurface, said: i32) {
        let strip = self
            .strips
            .iter_mut()
            .find(|s| s.layer.wl_surface() == surface);
        if let Some(strip) = strip {
            strip.scale = scale_of(said);
            self.dirty = true;
        }
    }

    pub fn resize(&mut self, layer: &LayerSurface, width: u32) {
        if let Some(strip) = self.strips.iter_mut().find(|s| s.layer == *layer) {
            strip.width = Some(width.clamp(1, WIDEST));
            self.dirty = true;
        }
    }

    fn draw_if_dirty(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        for at in 0..self.strips.len() {
            if let Err(error) = self.draw(at) {
                eprintln!("sysdeck-bar: could not draw: {error}");
            }
        }
        // After the strips: it is where they put the icons that it goes by.
        self.tip_follow();
        if let Err(error) = self.draw_menu() {
            eprintln!("sysdeck-bar: could not draw the menu: {error}");
        }
        if let Err(error) = self.draw_tip() {
            eprintln!("sysdeck-bar: could not draw the tooltip: {error}");
        }
    }

    fn draw(&mut self, at: usize) -> Result<(), Box<dyn Error>> {
        let Some(strip) = self.strips.get(at) else {
            return Ok(());
        };
        let Some(width) = strip.width else {
            return Ok(());
        };
        let scale = strip.scale;
        let (wide, high) = (
            i32::try_from(width.saturating_mul(scale))?,
            i32::try_from(HEIGHT.saturating_mul(scale))?,
        );
        let stride = wide.checked_mul(4).ok_or("too wide")?;
        let (buffer, canvas) =
            self.pool
                .create_buffer(wide, high, stride, wl_shm::Format::Argb8888)?;
        let buttons: Vec<_> = self
            .workspaces
            .of(&strip.output)
            .into_iter()
            .flat_map(|workspaces| workspaces.shown())
            .map(|workspace| Button {
                name: &workspace.name,
                active: workspace.active,
            })
            .collect();
        let mut canvas = Canvas::scaled(canvas, width, scale);
        let song = self.song.as_deref();
        let notice = self.capturing.words();
        let icons: Vec<_> = self.tray.shown().map(tray::icon_of).collect();
        let said = Said {
            words: &self.words,
            song,
            notice: notice.as_deref(),
            icons: &icons,
        };
        self.painter.paint(&mut canvas, &buttons, said);
        let surface = strip.layer.wl_surface();
        surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(surface)?;
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        Ok(())
    }
}
