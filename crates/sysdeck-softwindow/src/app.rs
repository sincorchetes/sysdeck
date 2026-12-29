//! The window and the loop that runs it: the connection, the program in the PTY, the keys, the
//! timers, and what was painted (`docs/design/kiosk.md`, "The loop of the client").

use std::error::Error;
use std::time::Duration;

use sysdeck_softgrid::{Rect, SoftGrid};
use sysdeck_terminal::host::{Session, Spawner};
use sysdeck_wayland::compositor::CompositorState;
use sysdeck_wayland::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_wayland::reexports::calloop::{EventLoop, LoopHandle, LoopSignal};
use sysdeck_wayland::reexports::calloop_wayland_source::WaylandSource;
use sysdeck_wayland::reexports::wayland_client::globals::registry_queue_init;
use sysdeck_wayland::reexports::wayland_client::{Connection, QueueHandle};
use sysdeck_wayland::seat::keyboard::{Keyboard, Keyboards, Modifiers};
use sysdeck_wayland::seat::{Seat, SeatState};
use sysdeck_wayland::shm::{Buffer, Pool, ShmState};
use sysdeck_wayland::xdg_shell::{Toplevel, XdgShellState};

use crate::answers::Answers;
use crate::frames::Frames;
use crate::mode::Mode;
use crate::repeat::Repeat;

/// The size of the text, in pixels. The scale of the output is not followed yet.
const FONT: f32 = 18.0;
/// The size asked of the program before the compositor says one, and the one used if it never does.
pub(crate) const FALLBACK: (u32, u32) = (1280, 720);
/// The cursor is on for this long and off for as long.
const BLINK: Duration = Duration::from_millis(530);
/// The buffers of the window: one is on the screen while the other is written.
pub(crate) const BUFFERS: usize = 2;

pub struct App {
    pub(crate) queue: QueueHandle<App>,
    pub(crate) events: LoopHandle<'static, App>,
    signal: LoopSignal,
    pub(crate) seats: SeatState,
    pub(crate) keyboards: Keyboards,
    pub(crate) keyboard_of: Vec<(Seat, Keyboard)>,
    pub(crate) repeat: Repeat,
    pub(crate) modifiers: Modifiers,
    pub(crate) pool: Pool,
    pub(crate) window: Toplevel,
    // The base of the windows is let go after the window that was made with it.
    _shell: XdgShellState,
    pub(crate) mode: Mode,
    pub(crate) spawner: Box<dyn Spawner>,
    pub(crate) session: Option<Box<dyn Session>>,
    pub(crate) screen: vt100::Parser<Answers>,
    pub(crate) soft: SoftGrid,
    pub(crate) frames: Frames,
    pub(crate) buffers: Vec<Buffer>,
    /// The size in pixels that the compositor gave, once it has.
    pub(crate) surface: Option<(u32, u32)>,
    /// What was painted and not yet told to the compositor, because no buffer was free.
    pub(crate) owed: Vec<Rect>,
    pub(crate) dirty: bool,
    /// A frame was asked for and has not come: nothing is drawn until it does.
    pub(crate) frame_pending: bool,
    pub(crate) focused: bool,
    pub(crate) blink_on: bool,
    /// The program ended, or the compositor closed the window, or something failed: the loop is
    /// to end.
    pub ended: bool,
    /// Why it ended, if it was not because the program did.
    pub failure: Option<String>,
}

/// The loop and what it runs.
pub struct Client {
    events: EventLoop<'static, App>,
    pub app: App,
}

pub(crate) fn cells(n: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(n).unwrap_or(std::num::NonZeroU16::MIN)
}

impl Client {
    pub fn new(
        connection: Connection,
        spawner: Box<dyn Spawner>,
        mode: Mode,
    ) -> Result<Self, Box<dyn Error>> {
        let (globals, queue) = registry_queue_init::<App>(&connection)?;
        let queue_handle = queue.handle();
        let events: EventLoop<'static, App> = EventLoop::try_new()?;
        let shm = ShmState::bind(&globals, &queue_handle)?;
        let compositor = CompositorState::bind(&globals, &queue_handle)?;
        let shell = XdgShellState::bind(&globals, &queue_handle)?;
        let window = shell.create(compositor.create_surface(&queue_handle), (), &queue_handle);
        window.set_title(mode.title());
        window.set_app_id(mode.app_id());
        window.set_fullscreen(None);
        window.commit();
        let app = App {
            queue: queue_handle.clone(),
            events: events.handle(),
            signal: events.get_signal(),
            seats: SeatState::new(&globals, &queue_handle),
            keyboards: Keyboards::new(),
            keyboard_of: Vec::new(),
            repeat: Repeat::default(),
            modifiers: Modifiers::default(),
            pool: shm.pool(64 * 1024, &queue_handle)?,
            window,
            _shell: shell,
            mode,
            spawner,
            session: None,
            screen: vt100::Parser::new_with_callbacks(cells(24), cells(80), 0, Answers::new()),
            soft: SoftGrid::new(FONT),
            frames: Frames::new(BUFFERS),
            buffers: Vec::new(),
            surface: None,
            owed: Vec::new(),
            dirty: false,
            frame_pending: false,
            focused: false,
            blink_on: true,
            ended: false,
            failure: None,
        };
        WaylandSource::new(connection, queue).insert(events.handle())?;
        let blink = Timer::from_duration(BLINK);
        events.handle().insert_source(blink, |_, (), app| {
            app.blink();
            TimeoutAction::ToDuration(BLINK)
        })?;
        Ok(Self { events, app })
    }

    /// One turn of the loop: what is there to take, waiting up to `timeout`, and then what is to be
    /// drawn.
    pub fn step(&mut self, timeout: Duration) -> std::io::Result<()> {
        self.events.dispatch(timeout, &mut self.app)?;
        self.app.draw_if_dirty();
        Ok(())
    }

    /// Runs until the program ends, the compositor closes the window, or something fails.
    pub fn run(mut self) -> Result<(), String> {
        let ended = self
            .events
            .run(None, &mut self.app, |app| app.draw_if_dirty());
        match (self.app.failure.take(), ended) {
            (Some(reason), _) => Err(reason),
            (None, Err(error)) => Err(error.to_string()),
            (None, Ok(())) => Ok(()),
        }
    }
}

impl App {
    /// Writes to the program: where it is gone, its output says so.
    pub(crate) fn send(&mut self, bytes: &[u8]) {
        if let Some(session) = self.session.as_mut() {
            let _ = session.write_all(bytes);
        }
    }

    /// The loop ends after this turn.
    pub(crate) fn stop(&mut self) {
        self.ended = true;
        self.signal.stop();
    }

    /// The loop ends, and says why.
    pub(crate) fn fail(&mut self, reason: String) {
        self.failure.get_or_insert(reason);
        self.stop();
    }

    pub(crate) fn blink(&mut self) {
        self.blink_on = !self.blink_on;
        // Blinking is for the window that has the keyboard; the cursor of the others stays.
        self.dirty |= self.focused;
    }
}
