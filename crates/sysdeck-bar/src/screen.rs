//! The Wayland side: a strip at the top of the screen, redrawn only when what it says changed.

use std::error::Error;

use jiff::ZonedDateTime;
use sysdeck_canvas::scale_of;
use sysdeck_wayland::compositor::CompositorState;
use sysdeck_wayland::layer_shell::{
    Anchor, KeyboardInteractivity, Layer, LayerShellState, LayerSurface,
};
use sysdeck_wayland::output::{Output, OutputState};
use sysdeck_wayland::reexports::calloop::channel::{self, Event};
use sysdeck_wayland::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_wayland::reexports::calloop::{EventLoop, LoopHandle};
use sysdeck_wayland::reexports::calloop_wayland_source::WaylandSource;
use sysdeck_wayland::reexports::wayland_client::globals::registry_queue_init;
use sysdeck_wayland::reexports::wayland_client::protocol::{wl_output, wl_surface};
use sysdeck_wayland::reexports::wayland_client::{Connection, QueueHandle};
use sysdeck_wayland::seat::keyboard::{Keyboard, Keyboards};
use sysdeck_wayland::seat::pointer::Pointer;
use sysdeck_wayland::seat::{Seat, SeatState};
use sysdeck_wayland::shm::{Pool, ShmState};
use sysdeck_wayland::workspace::{Group, Workspace, WorkspaceState};

use crate::battery::{self, Charge};
use crate::capturing::{self, Capture};
use crate::indicators::{self, Indicators};
use crate::picture::{HEIGHT, Painter};
use crate::playing;
use crate::status;
use crate::tray::{self, Tray};
use crate::workspaces::Groups;

mod clicks;
mod colors;
mod draw;
mod events;
mod keys;
mod popup;
mod tip;
mod workspace_events;

/// The widest screen that is drawn: sizes come from the compositor.
const WIDEST: u32 = 16_384;
/// The most screens with a strip.
const SCREENS: usize = 8;

/// What a layer of the bar is, which comes back with what the compositor says of it.
#[derive(Clone, PartialEq, Eq)]
pub enum Part {
    /// The strip of a screen.
    Strip(wl_output::WlOutput),
    /// The menu of an app of the tray or of an indicator.
    Menu,
    /// The tooltip.
    Tip,
}

pub struct Bar {
    pub outputs: OutputState,
    pub seats: SeatState,
    /// The keymaps and the state of the keyboards, which are not for another thread.
    pub keyboards: Keyboards,
    /// The pointer and the keyboard of each seat that has one; dropping one lets it go.
    pub pointer_of: Vec<(Seat, Pointer)>,
    pub keyboard_of: Vec<(Seat, Keyboard)>,
    /// The key of the menu that is held down, which goes on by itself.
    pub repeat: keys::Repeat,
    pool: Pool,
    pub(crate) painter: Painter,
    compositor: CompositorState,
    layer_shell: LayerShellState,
    pub queue: QueueHandle<Bar>,
    /// One for each screen.
    strips: Vec<Strip>,
    /// To ask for a workspace; `None` where the compositor lists none.
    manager: Option<WorkspaceState>,
    pub workspaces: Groups<Workspace, Group, wl_output::WlOutput>,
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
    pub events: LoopHandle<'static, Bar>,
    pub(crate) indicators: Indicators,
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
    let (tell_marks, marks_changed) = channel::channel();
    let shm = ShmState::bind(&globals, &handle)?;
    let mut bar = Bar {
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        keyboards: Keyboards::new(),
        pointer_of: Vec::new(),
        keyboard_of: Vec::new(),
        repeat: keys::Repeat::default(),
        pool: shm.pool(4096, &handle)?,
        painter: Painter::new(sysdeck_look::current()),
        compositor: CompositorState::bind(&globals, &handle)?,
        layer_shell: LayerShellState::bind(&globals, &handle)?,
        queue: handle.clone(),
        strips: Vec::new(),
        manager: WorkspaceState::bind(&globals, &handle).ok(),
        workspaces: Groups::default(),
        charge: None,
        song: None,
        capturing: Capture::default(),
        tray: Tray::default(),
        bus: None,
        menu: popup::Menus::new(tell_menus),
        tip: tip::Tip::default(),
        events: events.handle(),
        indicators: Indicators::new(tell_marks),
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
    indicators::follow(&events.handle(), marks_changed)?;
    indicators::apply(&mut bar, indicators::chosen());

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
    pub fn cover(&mut self, output: &Output) {
        let output = output.as_proxy();
        if self.strips.len() >= SCREENS || self.strips.iter().any(|s| s.output == *output) {
            return;
        }
        let layer = self.layer_shell.create(
            self.compositor.create_surface(&self.queue),
            Some(output),
            Layer::Top,
            "sysdeck-bar",
            Part::Strip(output.clone()),
            &self.queue,
        );
        layer.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
        layer.set_size(0, HEIGHT);
        layer.set_exclusive_zone(i32::try_from(HEIGHT).unwrap_or(0));
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();
        self.strips.push(Strip {
            output: output.clone(),
            layer,
            width: None,
            scale: 1,
        });
    }

    /// A screen is gone, or its strip was taken away.
    pub fn uncover(&mut self, output: &wl_output::WlOutput) {
        self.strips.retain(|s| s.output != *output);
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

    pub fn resize(&mut self, output: &wl_output::WlOutput, width: u32) {
        if let Some(strip) = self.strips.iter_mut().find(|s| s.output == *output) {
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
}
