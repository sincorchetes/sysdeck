//! Everything the compositor knows: the protocols, the seat, the windows and their tree.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::desktop::{PopupGrab, PopupManager, Space, Window};
use smithay::input::keyboard::Keycode;
use smithay::input::{Seat, SeatState};
use smithay::reexports::calloop::LoopSignal;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::wayland::compositor::{CompositorClientState, CompositorState};
use smithay::wayland::dmabuf::{DmabufState, ImportNotifier};
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::shell::xdg::XdgShellState;
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shm::ShmState;
use sysdeck_wm_tree::{Desktop, WindowId};

use crate::floating::Drag;
use crate::sync::ExplicitSync;

pub struct State {
    pub display: DisplayHandle,
    pub stop: LoopSignal,
    pub started: Instant,
    socket: OsString,

    pub compositor: CompositorState,
    pub xdg_shell: XdgShellState,
    pub shm: ShmState,
    pub dmabuf: DmabufState,
    /// Buffers of programs that wait for the renderer to take them.
    pub imports: Vec<(Dmabuf, ImportNotifier)>,
    pub sync: ExplicitSync,
    pub data_device: DataDeviceState,
    pub seat_state: SeatState<State>,
    pub seat: Seat<State>,
    pub popups: PopupManager,
    /// The menu that holds the input.
    pub menu: Option<PopupGrab<State>>,
    // Held so their globals stay announced.
    _output_manager: OutputManagerState,
    _decorations: XdgDecorationState,

    pub desktop: Desktop,
    pub windows: HashMap<WindowId, Window>,
    pub space: Space<Window>,
    next_window: u64,
    /// Keys taken as shortcuts and not yet released: their release is not for the client.
    pub taken_keys: HashSet<Keycode>,
    /// Windows that have not drawn anything yet.
    pub unseen: HashSet<WindowId>,
    /// The floating window held with the pointer.
    pub drag: Option<Drag>,
    pub needs_redraw: bool,
}

impl State {
    pub fn new(
        display: &DisplayHandle,
        stop: LoopSignal,
        socket: OsString,
        sync: ExplicitSync,
    ) -> Result<Self, Box<dyn Error>> {
        let mut seat_state = SeatState::new();
        let mut seat = seat_state.new_wl_seat(display, "seat0");
        // The keyboard layout comes from XKB_DEFAULT_LAYOUT and its siblings.
        seat.add_keyboard(Default::default(), 200, 25)?;
        seat.add_pointer();
        Ok(Self {
            display: display.clone(),
            stop,
            started: Instant::now(),
            socket,
            compositor: CompositorState::new::<Self>(display),
            xdg_shell: XdgShellState::new::<Self>(display),
            shm: ShmState::new::<Self>(display, vec![]),
            dmabuf: DmabufState::new(),
            imports: Vec::new(),
            sync,
            data_device: DataDeviceState::new::<Self>(display),
            seat_state,
            seat,
            popups: PopupManager::default(),
            menu: None,
            _output_manager: OutputManagerState::new_with_xdg_output::<Self>(display),
            _decorations: XdgDecorationState::new::<Self>(display),
            desktop: Desktop::default(),
            windows: HashMap::new(),
            space: Space::default(),
            next_window: 0,
            taken_keys: HashSet::new(),
            unseen: HashSet::new(),
            drag: None,
            needs_redraw: true,
        })
    }

    pub fn new_window_id(&mut self) -> WindowId {
        self.next_window = self.next_window.saturating_add(1);
        WindowId(self.next_window)
    }

    /// Starts a program inside this compositor, never in the host's.
    pub fn start(&self, program: &OsStr, arguments: &[OsString]) {
        let child = Command::new(program)
            .args(arguments)
            .env("WAYLAND_DISPLAY", &self.socket)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY")
            .spawn();
        match child {
            // Waited for, so it does not stay as a zombie.
            Ok(mut child) => {
                thread::spawn(move || child.wait());
            }
            Err(error) => eprintln!(
                "sysdeck-wm: could not start {}: {error}",
                program.to_string_lossy()
            ),
        }
    }
}

/// What is kept for each client.
#[derive(Default)]
pub struct ClientState {
    pub compositor: CompositorClientState,
    gone: AtomicBool,
}

impl ClientState {
    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }
}

impl ClientData for ClientState {
    fn initialized(&self, _client: ClientId) {}
    fn disconnected(&self, _client: ClientId, _reason: DisconnectReason) {
        self.gone.store(true, Ordering::Relaxed);
    }
}
