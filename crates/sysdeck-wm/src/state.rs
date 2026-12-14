//! Everything the compositor knows: the protocols, the seat, the windows and their tree.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::desktop::{PopupGrab, PopupManager, Space, Window};
use smithay::input::keyboard::{Keycode, ModifiersState};
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatState};
use smithay::reexports::calloop::{LoopHandle, LoopSignal};
use smithay::reexports::wayland_server::{Client, DisplayHandle};
use smithay::wayland::compositor::CompositorState;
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
use crate::bell::Bell;
use crate::buffers::BufferKinds;
use crate::capture::Capture;
use crate::client::ClientState;
use crate::clipboard::DataControl;
use crate::compat::Compat;
use crate::floating::Drag;
use crate::idle::Idle;
use crate::inhibit::Inhibit;
use crate::layers::layer_shell;
use crate::lock::Lock;
use crate::pointer::Extensions;
use crate::ruling::Ruling;
use crate::sandbox::Sandbox;
use crate::shot::Shot;
use crate::sync::ExplicitSync;
use crate::tearing::Tearing;
use crate::toplevel_drag::ToplevelDrag;
use crate::toplevels::Toplevels;
use crate::touchpad::Touchpads;
use crate::veil::Veil;
use crate::wishes::Wishes;
use crate::workspaces::Workspaces;
use crate::xwayland::XServer;

pub struct State {
    pub display: DisplayHandle,
    pub stop: LoopSignal,
    pub socket: OsString,

    pub compositor: CompositorState,
    pub xdg_shell: XdgShellState,
    pub shm: ShmState,
    pub dmabuf: DmabufState,
    /// Buffers of programs that wait for the renderer to take them.
    pub imports: Vec<(Dmabuf, ImportNotifier)>,
    /// Who sees the screen, and what they wait for.
    pub capture: Capture,
    /// The windows, as a list for the programs that may see the screen.
    pub toplevels: Toplevels,
    pub sync: ExplicitSync,
    pub lock: Lock,
    pub idle: Idle,
    pub layer_shell: WlrLayerShellState,
    pub workspaces: Workspaces,
    pub tearing: Tearing,
    pub ruling: Ruling,
    pub inhibit: Inhibit,
    pub bell: Bell,
    pub toplevel_drag: ToplevelDrag,
    pub sandbox: Sandbox,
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
    /// What the user wants of each monitor.
    pub wishes: Wishes,
    /// Darker over the monitors with no backlight, while the session service asks.
    pub veil: Veil,
    /// The number the last screen connected was given.
    pub last_output: u32,
    /// Keys taken as shortcuts and not yet released: their release is not for the client.
    pub taken_keys: HashSet<Keycode>,
    pub tile_resize: crate::tile_resize::TileResize,
    /// Windows that have not drawn anything yet.
    pub unseen: HashSet<WindowId>,
    /// The floating window held with the pointer.
    pub drag: Option<Drag>,
    pub needs_redraw: bool,
    /// What the programs commit, said at the end under `SYSDECK_WM_TIMINGS`.
    pub buffers: BufferKinds,
    /// There is no host: we draw the pointer, and Super is the key of the shortcuts.
    pub bare: bool,
    pub cursor: CursorImageStatus,
    /// The console asked for with Ctrl+Alt+F1 to F12.
    pub switch_to: Option<i32>,
    pub touchpads: Touchpads,
    /// A screenshot asked for and not yet taken.
    pub shot: Option<Shot>,
    /// The recorder, while there is one.
    pub recording: Option<Client>,
    /// What the recorder is told for the part of the screen that the user is choosing.
    pub pending_area: Option<Vec<OsString>>,
    /// The display of X programs, once `xwayland-satellite` was started.
    pub x_display: Option<OsString>,
    /// What listens for X programs and starts the satellite for them.
    pub x_server: Option<XServer>,
    _extensions: Extensions,
    pub compat: Compat,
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
        let compat = Compat::new(display);
        Ok(Self {
            display: display.clone(),
            stop,
            socket,
            compositor: CompositorState::new::<Self>(display),
            xdg_shell: XdgShellState::new::<Self>(display),
            shm: ShmState::new::<Self>(display, vec![]),
            dmabuf: DmabufState::new(),
            imports: Vec::new(),
            capture: Capture::new(display),
            toplevels: Toplevels::new(display),
            sync,
            lock: Lock::new(display),
            bell: Bell::new(display, events.clone()),
            toplevel_drag: ToplevelDrag::new(display),
            sandbox: Sandbox::new(display, events.clone()),
            idle: Idle::new(display, events),
            layer_shell: layer_shell(display),
            workspaces: Workspaces::new(display),
            tearing: Tearing::new(display),
            ruling: Ruling::default(),
            inhibit: Inhibit::new(display),
            data_device: DataDeviceState::new::<Self>(display),
            data_control: DataControl::new(display, compat.selected()),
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
            last_output: 0,
            wishes: Wishes::default(),
            veil: Veil::default(),
            taken_keys: HashSet::new(),
            tile_resize: Default::default(),
            unseen: HashSet::new(),
            drag: None,
            needs_redraw: true,
            buffers: BufferKinds::default(),
            bare: false,
            cursor: CursorImageStatus::default_named(),
            switch_to: None,
            touchpads: Touchpads::default(),
            shot: None,
            recording: None,
            pending_area: None,
            x_display: None,
            x_server: None,
            _extensions: Extensions::new(display),
            compat,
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
        arguments: &[OsString],
        client: ClientState,
    ) -> io::Result<Client> {
        self.start_session_program_with(program, arguments, client, None)
    }

    /// The same, with `output` as the output of the program, and a word in its environment that
    /// says so: a channel that only that program holds.
    pub fn start_session_program_with(
        &mut self,
        program: &OsStr,
        arguments: &[OsString],
        client: ClientState,
        output: Option<UnixStream>,
    ) -> io::Result<Client> {
        let (ours, theirs) = UnixStream::pair()?;
        let client = self.display.insert_client(ours, Arc::new(client))?;
        let mut command = self.command(program);
        command
            .args(arguments)
            .env_remove("WAYLAND_DISPLAY")
            // For what it starts itself, which connects as any program does.
            .env("SYSDECK_WM_DISPLAY", &self.socket)
            .env("WAYLAND_SOCKET", "0")
            .stdin(Stdio::from(OwnedFd::from(theirs)));
        if let Some(output) = output {
            command
                .env("SYSDECK_WM_PIXELS", "1")
                .stdout(Stdio::from(OwnedFd::from(output)));
        }
        self.run_command(command)?;
        Ok(client)
    }

    pub fn command(&self, program: &OsStr) -> Command {
        let mut command = Command::new(program);
        command
            .env("WAYLAND_DISPLAY", &self.socket)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY");
        // Never the host's: ours, or none.
        if let Some(display) = &self.x_display {
            command.env("DISPLAY", display);
        }
        command
    }

    pub fn run_command(&self, mut command: Command) -> io::Result<()> {
        let mut child = command.spawn()?;
        // Waited for, so it does not stay as a zombie.
        thread::spawn(move || child.wait());
        Ok(())
    }
}
