//! The lock of the screen (`ext-session-lock`). While locked only the surface of the locker is
//! drawn and given input, and only the locker can unlock: if it dies the screen stays locked
//! until a new one takes over. The compositor locks by itself as soon as it is asked to, before
//! the locker is there: the locker draws the box and asks for the password, it is not what
//! keeps the session closed. The protocol is offered to the program we start for it and to
//! nobody else.

use std::env;
use std::ffi::OsString;

use sysdeck_compositor::backend::input::InputTime;
use sysdeck_compositor::input::pointer::MotionEvent;
use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_output::WlOutput;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle};
use sysdeck_compositor::utils::{IsAlive, SERIAL_COUNTER};
use sysdeck_compositor::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};
use sysdeck_wm_tree::OutputId;

use crate::client::ClientState;
use crate::logind::Hint;
use crate::monitors::id_of;
use crate::state::State;

const LOCKER: &str = "sysdeck-lock";

pub struct Lock {
    protocol: SessionLockManagerState,
    locked: bool,
    /// Locked, and not every screen has shown a frame without the windows yet.
    covering: bool,
    /// Who is told the screen is locked, once a frame without the windows has been drawn.
    waiting: Option<SessionLocker>,
    /// One for each screen the locker covered.
    surfaces: Vec<(OutputId, LockSurface)>,
    /// The screens that have shown a locked frame since the locker asked.
    seen: Vec<OutputId>,
    /// The client of the locker we started, to know whether it is still there.
    locker: Option<Client>,
    /// Tells logind whether the screen is locked.
    pub hint: Hint,
}

impl Lock {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            protocol: SessionLockManagerState::new::<State, _>(display, is_locker),
            locked: false,
            covering: false,
            waiting: None,
            surfaces: Vec::new(),
            seen: Vec::new(),
            locker: None,
            hint: Hint::default(),
        }
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// The surface that is shown on a screen instead of everything else.
    pub fn surface_on(&self, screen: OutputId) -> Option<&WlSurface> {
        self.surfaces()
            .find(|(of, _)| *of == screen)
            .map(|(_, surface)| surface)
    }

    fn surfaces(&self) -> impl Iterator<Item = (OutputId, &WlSurface)> {
        self.surfaces
            .iter()
            .map(|(screen, surface)| (*screen, surface.wl_surface()))
            .filter(|(_, surface)| surface.alive())
    }

    /// True once after a surface of the locker is gone: what it drew must leave the screen.
    pub fn lost_surface(&mut self) -> bool {
        let before = self.surfaces.len();
        self.surfaces.retain(|(_, s)| s.wl_surface().alive());
        self.surfaces.len() != before
    }

    /// A screen was unplugged.
    pub fn forget(&mut self, screen: OutputId) {
        self.surfaces.retain(|(of, _)| *of != screen);
    }

    /// Whether every screen has shown a frame without the windows since the screen was locked.
    #[cfg(test)]
    pub(crate) fn is_covered(&self) -> bool {
        self.locked && !self.covering
    }

    /// A locked frame is on a screen. When every screen has one, logind is told that the
    /// session is locked, and so is the locker if one asked: with or without a locker, nothing
    /// of the windows is on a screen from then on.
    fn shown(&mut self, screen: OutputId, screens: &[OutputId]) {
        if !self.covering {
            return;
        }
        if !self.seen.contains(&screen) {
            self.seen.push(screen);
        }
        if screens.iter().all(|screen| self.seen.contains(screen)) {
            self.seen.clear();
            self.covering = false;
            if let Some(waiting) = self.waiting.take() {
                waiting.lock();
            }
            self.hint.set(true);
        }
    }

    fn has_locker(&self) -> bool {
        self.locker.as_ref().is_some_and(|client| {
            let state = client.get_data::<ClientState>();
            state.is_some_and(|state| !state.is_gone())
        })
    }
}

fn is_locker(client: &Client) -> bool {
    client
        .get_data::<ClientState>()
        .is_some_and(ClientState::may_lock)
}

impl State {
    /// Locks the screen and starts the locker, unless one of ours is already there.
    pub fn lock_screen(&mut self) {
        let program = env::var_os("SYSDECK_WM_LOCKER").unwrap_or_else(|| OsString::from(LOCKER));
        self.lock_with(&program);
    }

    /// The screen and the input are taken **first**, by the compositor itself, and then the
    /// locker is started: a locker that is not installed, cannot be started or ends without
    /// locking leaves a black screen that takes no input, never an open session. Only a locker
    /// unlocks, so the way out of that screen is the key that locks, which starts it again.
    pub(crate) fn lock_with(&mut self, program: &OsString) {
        if self.lock.has_locker() {
            return;
        }
        self.lock_now();
        if let Err(error) = self.start_locker(program) {
            eprintln!(
                "sysdeck-wm: could not start {}: {error}: the screen stays locked, with nothing \
                 to unlock it until a locker starts",
                program.to_string_lossy()
            );
        }
    }

    fn start_locker(&mut self, program: &OsString) -> std::io::Result<()> {
        let client = self.start_session_program(program, &[], ClientState::locker())?;
        self.lock.locker = Some(client);
        Ok(())
    }

    /// Takes the screen and the input away from everything else.
    pub fn lock_now(&mut self) {
        self.close_menu();
        self.forget_question("the screen was locked");
        self.drag = None;
        let (serial, time) = (SERIAL_COUNTER.next_serial(), InputTime::now());
        if let Some(pointer) = self.seat.get_pointer() {
            pointer.unset_grab(self, serial, time);
            let motion = MotionEvent {
                location: pointer.current_location(),
                serial,
                time,
            };
            pointer.motion(self, None, &motion);
            pointer.frame(self);
        }
        self.lock.locked = true;
        self.lock.covering = true;
        self.focus_lock_surface();
        self.needs_redraw = true;
    }

    /// The keyboard goes to the surface on the screen that had it, or to any.
    pub fn focus_lock_surface(&mut self) {
        let current = self.lock.surface_on(self.desktop.focused_output());
        let surface = current
            .or_else(|| self.lock.surfaces().next().map(|(_, surface)| surface))
            .cloned();
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, surface, SERIAL_COUNTER.next_serial());
        }
    }

    /// Each lock surface covers the whole of its screen.
    pub fn size_lock_surfaces(&self) {
        for (screen, surface) in &self.lock.surfaces {
            let Some(area) = self.output(*screen).and_then(|o| self.area_of(o)) else {
                continue;
            };
            surface.with_pending_state(|state| {
                state.size = Some((area.width, area.height).into());
            });
            surface.send_configure();
        }
    }

    /// A frame drawn while locked is on this screen.
    pub fn locked_frame_shown(&mut self, output: &Output) {
        if let Some(screen) = id_of(output) {
            let screens = self.screen_ids();
            self.lock.shown(screen, &screens);
        }
    }
}

impl SessionLockHandler for State {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.lock.protocol
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        // A second locker is refused (by dropping the confirmation) while the first holds on.
        if self.lock.locked && self.lock.surfaces().next().is_some() {
            return;
        }
        self.lock.surfaces.clear();
        self.lock.seen.clear();
        self.lock.waiting = Some(confirmation);
        self.lock_now();
    }

    fn unlock(&mut self) {
        self.lock.locked = false;
        self.lock.covering = false;
        self.lock.waiting = None;
        self.lock.surfaces.clear();
        self.lock.hint.set(false);
        self.arrange();
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        let Some(output) = Output::from_resource(&output) else {
            return;
        };
        let Some(screen) = id_of(&output) else {
            return;
        };
        // So that the locker knows the scale to draw at.
        output.enter(surface.wl_surface());
        self.lock.forget(screen);
        self.lock.surfaces.push((screen, surface));
        self.size_lock_surfaces();
        self.focus_lock_surface();
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests;
