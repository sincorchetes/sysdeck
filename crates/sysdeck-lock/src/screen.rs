//! The Wayland side: takes the lock, covers every monitor and redraws when something changes.

use std::error::Error;

use rust_i18n::t;
use sysdeck_canvas::Canvas;
use sysdeck_wayland::compositor::CompositorState;
use sysdeck_wayland::output::{Output, OutputState};
use sysdeck_wayland::reexports::wayland_client::globals::registry_queue_init;
use sysdeck_wayland::reexports::wayland_client::protocol::wl_output::WlOutput;
use sysdeck_wayland::reexports::wayland_client::{Connection, QueueHandle};
use sysdeck_wayland::seat::keyboard::{Keyboard, Keyboards};
use sysdeck_wayland::seat::{Seat, SeatState};
use sysdeck_wayland::session_lock::{LockSurface, SessionLock, SessionLockState};
use sysdeck_wayland::shm::{PixelFormat, Pool, ShmState};

use crate::Owner;
use crate::auth;
use crate::picture::{Painter, Words};
use crate::prompt::{Key, Prompt, Status};

mod handlers;

/// What the compositor calls back with: the lock itself, or the screen of a lock surface.
type Tag = Option<WlOutput>;

struct Covered {
    surface: LockSurface,
    output: Output,
    size: Option<(u32, u32)>,
    /// The pixels drawn to each of the screen.
    scale: u32,
}

pub struct Screen {
    owner: Owner,
    pub prompt: Prompt,
    pub seats: SeatState,
    /// The keymaps and the state of the keyboards, which are not for another thread.
    pub keyboards: Keyboards,
    /// The keyboard of each seat that has one; dropping one lets it go.
    pub keyboard_of: Vec<(Seat, Keyboard)>,
    /// Whether Control is held.
    pub control: bool,
    outputs: OutputState,
    compositor: CompositorState,
    pool: Pool,
    painter: Painter,
    lock: Option<SessionLock>,
    covered: Vec<Covered>,
    connection: Connection,
    pub queue: QueueHandle<Screen>,
    /// `Some` once there is nothing left to do: whether it ended well.
    done: Option<bool>,
}

pub fn run(owner: Owner) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut events) = registry_queue_init::<Screen>(&connection)?;
    let queue = events.handle();
    let shm = ShmState::bind(&globals, &queue)?;
    let lock = SessionLockState::bind(&globals, &queue)?.lock(None, &queue);
    let mut screen = Screen {
        owner,
        prompt: Prompt::default(),
        seats: SeatState::new(&globals, &queue),
        keyboards: Keyboards::new(),
        keyboard_of: Vec::new(),
        control: false,
        outputs: OutputState::new(&globals, &queue),
        compositor: CompositorState::bind(&globals, &queue)?,
        pool: shm.pool(4096, &queue)?,
        painter: Painter::new(sysdeck_look::current()),
        lock: Some(lock),
        covered: Vec::new(),
        connection,
        queue,
        done: None,
    };
    loop {
        events.blocking_dispatch(&mut screen)?;
        match screen.done {
            Some(true) => return Ok(()),
            Some(false) => return Err("the compositor did not lock the screen".into()),
            None => {}
        }
    }
}

impl Screen {
    /// A key was pressed on the lock screen.
    pub fn press(&mut self, key: Key<'_>) {
        let password = self.prompt.press(key);
        self.draw_all();
        let Some(password) = password else {
            return;
        };
        // Nothing is unlocked before the compositor said it is locked, and PAM is not asked
        // for a password that could not be used.
        if !self.lock.as_ref().is_some_and(SessionLock::is_locked) {
            self.prompt.refused();
            self.draw_all();
            return;
        }
        // PAM may take seconds after a wrong one: "checking" is shown before it is asked.
        if let Err(error) = self.connection.flush() {
            eprintln!("sysdeck-lock: {error}");
        }
        if auth::accepts(&self.owner.service, &self.owner.user, password) {
            self.unlock();
        } else {
            self.prompt.refused();
            self.draw_all();
        }
    }

    fn unlock(&mut self) {
        if let Some(lock) = self.lock.take()
            && let Err(lock) = lock.unlock()
        {
            self.lock = Some(lock);
            return;
        }
        // The compositor has to have read it before we leave.
        self.done = Some(self.connection.roundtrip().is_ok());
    }

    fn cover(&mut self, output: &Output) {
        let Some(lock) = &self.lock else {
            return;
        };
        if self.covered.iter().any(|c| c.output == *output) {
            return;
        }
        let proxy = output.as_proxy();
        let surface = self.compositor.create_surface(&self.queue);
        match lock.create_surface(surface, proxy, Some(proxy.clone()), &self.queue) {
            Ok(surface) => self.covered.push(Covered {
                surface,
                output: output.clone(),
                size: None,
                scale: 1,
            }),
            Err(refused) => eprintln!("sysdeck-lock: a screen was not covered: {refused:?}"),
        }
    }

    fn draw_all(&mut self) {
        for index in 0..self.covered.len() {
            if let Err(error) = self.draw(index) {
                eprintln!("sysdeck-lock: could not draw: {error}");
            }
        }
    }

    fn draw(&mut self, index: usize) -> Result<(), Box<dyn Error>> {
        let Some(covered) = self.covered.get(index) else {
            return Ok(());
        };
        let Some((width, height)) = covered.size else {
            return Ok(());
        };
        let status = self.prompt.status();
        let line = match status {
            Status::Asking => t!("lock.prompt"),
            Status::Checking => t!("lock.checking"),
            Status::Wrong => t!("lock.wrong"),
        };
        let (title, user, label) = (
            t!("lock.title"),
            t!("lock.user", name = self.owner.user.as_str()),
            t!("lock.password"),
        );
        let words = Words {
            title: &title,
            user: &user,
            label: &label,
            typed: self.prompt.length(),
            line: &line,
            wrong: status == Status::Wrong,
        };
        let scale = covered.scale;
        let (wide, high) = (
            i32::try_from(width.saturating_mul(scale))?,
            i32::try_from(height.saturating_mul(scale))?,
        );
        let stride = wide.checked_mul(4).ok_or("too wide")?;
        let mut pixels = self
            .pool
            .canvas(wide, high, stride, PixelFormat::Argb8888)?;
        let mut canvas = Canvas::scaled(pixels.pixels_mut(), width, scale);
        self.painter.paint(&mut canvas, height, &words);
        let buffer = self.pool.submit(pixels, &self.queue)?;
        let surface = covered.surface.wl_surface();
        surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(surface);
        surface.damage_buffer(0, 0, wide, high);
        covered.surface.commit();
        Ok(())
    }
}

impl Screen {
    pub fn has_keyboard(&self, seat: &Seat) -> bool {
        self.keyboard_of.iter().any(|(owner, _)| owner == seat)
    }
}
