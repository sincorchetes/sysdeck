//! The Wayland side: takes the lock, covers every monitor and redraws when something changes.

use std::error::Error;

use rust_i18n::t;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::{wl_output, wl_shm, wl_surface};
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::session_lock::{
    SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
    SessionLockSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_output, delegate_registry, delegate_session_lock, delegate_shm,
    registry_handlers,
};

use crate::Owner;
use crate::auth;
use crate::picture::{Painter, Words};
use crate::prompt::{Key, Prompt, Status};

/// The largest side of a monitor that is drawn: sizes come from the compositor.
const LARGEST: u32 = 16_384;

struct Covered {
    surface: SessionLockSurface,
    output: wl_output::WlOutput,
    size: Option<(u32, u32)>,
}

pub struct Screen {
    owner: Owner,
    pub prompt: Prompt,
    pub seats: SeatState,
    /// Whether Control is held.
    pub control: bool,
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    shm: Shm,
    pool: SlotPool,
    painter: Painter,
    lock: Option<SessionLock>,
    covered: Vec<Covered>,
    connection: Connection,
    queue: QueueHandle<Screen>,
    /// `Some` once there is nothing left to do: whether it ended well.
    done: Option<bool>,
}

pub fn run(owner: Owner) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut events) = registry_queue_init(&connection)?;
    let queue = events.handle();
    let shm = Shm::bind(&globals, &queue)?;
    let pool = SlotPool::new(4096, &shm)?;
    let lock = SessionLockState::new(&globals, &queue).lock(&queue)?;
    let mut screen = Screen {
        owner,
        prompt: Prompt::default(),
        seats: SeatState::new(&globals, &queue),
        control: false,
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &queue),
        compositor: CompositorState::bind(&globals, &queue)?,
        shm,
        pool,
        painter: Painter::new(sysdeck_look::current()),
        lock: Some(lock),
        covered: Vec::new(),
        connection: connection.clone(),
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
        if let Some(lock) = self.lock.take() {
            lock.unlock();
        }
        // The compositor has to have read it before we leave.
        self.done = Some(self.connection.roundtrip().is_ok());
    }

    fn cover(&mut self, output: wl_output::WlOutput) {
        let Some(lock) = &self.lock else {
            return;
        };
        if self.covered.iter().any(|c| c.output == output) {
            return;
        }
        let surface = self.compositor.create_surface(&self.queue);
        let surface = lock.create_lock_surface(surface, &output, &self.queue);
        self.covered.push(Covered {
            surface,
            output,
            size: None,
        });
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
        let words = Words {
            user: self.owner.user.as_str(),
            typed: self.prompt.length(),
            line: &line,
            wrong: status == Status::Wrong,
        };
        let (wide, high) = (i32::try_from(width)?, i32::try_from(height)?);
        let stride = wide.checked_mul(4).ok_or("too wide")?;
        let (buffer, canvas) =
            self.pool
                .create_buffer(wide, high, stride, wl_shm::Format::Argb8888)?;
        self.painter.paint(canvas, width, height, &words);
        let surface = covered.surface.wl_surface();
        buffer.attach_to(surface)?;
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        Ok(())
    }
}

impl SessionLockHandler for Screen {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {}

    // Refused or taken away: there is nothing we may show.
    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.done = Some(false);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: SessionLockSurface,
        configure: SessionLockSurfaceConfigure,
        _serial: u32,
    ) {
        let (width, height) = configure.new_size;
        let ours = self
            .covered
            .iter_mut()
            .find(|c| c.surface.wl_surface() == surface.wl_surface());
        if let Some(covered) = ours {
            covered.size = Some((width.min(LARGEST), height.min(LARGEST)));
            self.draw_all();
        }
    }
}

impl OutputHandler for Screen {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    // Surfaces are asked for as soon as a monitor is known: the compositor says locked only
    // when it has something to show.
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.cover(output);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.covered.retain(|c| c.output != output);
    }
}

impl CompositorHandler for Screen {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl ShmHandler for Screen {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Screen {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(Screen);
delegate_output!(Screen);
delegate_session_lock!(Screen);
delegate_shm!(Screen);
delegate_registry!(Screen);
