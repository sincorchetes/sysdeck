//! Everything the compositor knows: the protocols, the seat, the windows and their tree.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::desktop::{PopupGrab, PopupManager, Space, Window};
use smithay::input::keyboard::{Keycode, ModifiersState};
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatState};
use smithay::reexports::calloop::{LoopHandle, LoopSignal};
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::{Client, DisplayHandle};
use smithay::wayland::compositor::{CompositorClientState, CompositorState};
use smithay::wayland::dmabuf::{DmabufState, ImportNotifier};
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::shell::wlr_layer::WlrLayerShellState;
use smithay::wayland::shell::xdg::XdgShellState;
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shm::ShmState;
use sysdeck_look::Colors;
use sysdeck_wm_tree::{Desktop, WindowId};

use crate::app::App;
use crate::clipboard::DataControl;
use crate::floating::Drag;
use crate::idle::Idle;
use crate::layers::layer_shell;
use crate::lock::Lock;
use crate::sync::ExplicitSync;
use crate::touchpad::Touchpads;
use crate::workspaces::Workspaces;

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
    pub lock: Lock,
    pub idle: Idle,
    pub layer_shell: WlrLayerShellState,
    pub workspaces: Workspaces,
    pub data_device: DataDeviceState,
    pub data_control: DataControl,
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
    /// There is no host: we draw the pointer, and Super is the key of the shortcuts.
    pub bare: bool,
    pub cursor: CursorImageStatus,
    /// The console asked for with Ctrl+Alt+F1 to F12.
    pub switch_to: Option<i32>,
    pub touchpads: Touchpads,
    /// The colors of the profile chosen in sysdeck.
    pub colors: Colors,
}

impl State {
    pub fn new(
        display: &DisplayHandle,
        stop: LoopSignal,
        socket: OsString,
        sync: ExplicitSync,
        events: LoopHandle<'static, App>,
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
            lock: Lock::new(display),
            idle: Idle::new(display, events),
            layer_shell: layer_shell(display),
            workspaces: Workspaces::new(display),
            data_device: DataDeviceState::new::<Self>(display),
            data_control: DataControl::new(display),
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
            bare: false,
            cursor: CursorImageStatus::default_named(),
            switch_to: None,
            touchpads: Touchpads::default(),
            colors: sysdeck_look::current(),
        })
    }

    pub fn on_bare_screen(&mut self) {
        self.bare = true;
    }

    /// What was held, as the shortcuts see it: they are written for Alt, and on the bare
    /// screen Super takes its place.
    pub fn as_shortcut(&self, held: &ModifiersState) -> ModifiersState {
        if !self.bare {
            return *held;
        }
        ModifiersState {
            alt: held.logo,
            logo: held.alt,
            ..*held
        }
    }

    pub fn new_window_id(&mut self) -> WindowId {
        self.next_window = self.next_window.saturating_add(1);
        WindowId(self.next_window)
    }

    /// Starts a program inside this compositor, never in the host's.
    pub fn start(&self, program: &OsStr, arguments: &[OsString]) {
        let mut command = self.command(program);
        command.args(arguments);
        if let Err(error) = self.run_command(command) {
            eprintln!(
                "sysdeck-wm: could not start {}: {error}",
                program.to_string_lossy()
            );
        }
    }

    /// Starts a program of the session: it gets a connection of its own as its input, which
    /// no other program can reach, and so what that connection is allowed to ask for.
    pub fn start_session_program(
        &mut self,
        program: &OsStr,
        client: ClientState,
    ) -> io::Result<Client> {
        let (ours, theirs) = UnixStream::pair()?;
        let client = self.display.insert_client(ours, Arc::new(client))?;
        let mut command = self.command(program);
        command
            .env_remove("WAYLAND_DISPLAY")
            .env("WAYLAND_SOCKET", "0")
            .stdin(Stdio::from(OwnedFd::from(theirs)));
        self.run_command(command)?;
        Ok(client)
    }

    pub fn command(&self, program: &OsStr) -> Command {
        let mut command = Command::new(program);
        command
            .env("WAYLAND_DISPLAY", &self.socket)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY");
        command
    }

    pub fn run_command(&self, mut command: Command) -> io::Result<()> {
        let mut child = command.spawn()?;
        // Waited for, so it does not stay as a zombie.
        thread::spawn(move || child.wait());
        Ok(())
    }
}

/// What is kept for each client.
#[derive(Default)]
pub struct ClientState {
    pub compositor: CompositorClientState,
    gone: AtomicBool,
    role: Role,
}

/// What a client may ask for. The session ones are the programs we start ourselves.
#[derive(Default, PartialEq, Eq)]
enum Role {
    #[default]
    Application,
    Locker,
    Bar,
    Notifier,
    Agent,
}

impl ClientState {
    /// The program started to lock the screen.
    pub fn locker() -> Self {
        Self {
            role: Role::Locker,
            ..Self::default()
        }
    }

    /// The program started to be the bar.
    pub fn bar() -> Self {
        Self {
            role: Role::Bar,
            ..Self::default()
        }
    }

    /// The program started to show notifications.
    pub fn notifier() -> Self {
        Self {
            role: Role::Notifier,
            ..Self::default()
        }
    }

    /// Whether it may draw over the windows (`layer-shell`).
    pub fn may_draw_over(&self) -> bool {
        matches!(self.role, Role::Bar | Role::Notifier | Role::Agent)
    }

    /// The program that asks for passwords.
    pub fn agent() -> Self {
        Self {
            role: Role::Agent,
            ..Self::default()
        }
    }

    /// Whether a surface of it may keep the keyboard to itself: only to ask for a password,
    /// so that nothing else can take the keys.
    pub fn may_take_the_keyboard(&self) -> bool {
        self.role == Role::Agent
    }

    pub fn may_lock(&self) -> bool {
        self.role == Role::Locker
    }

    pub fn is_bar(&self) -> bool {
        self.role == Role::Bar
    }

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
