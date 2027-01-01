//! Everything the compositor knows: the protocols, the seat, the windows and their tree.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ffi::OsString;

use sysdeck_compositor::backend::allocator::dmabuf::Dmabuf;
use sysdeck_compositor::desktop::{PopupGrab, PopupManager, Space, Window};
use sysdeck_compositor::input::keyboard::{Keycode, ModifiersState};
use sysdeck_compositor::input::pointer::CursorImageStatus;
use sysdeck_compositor::input::{Seat, SeatState};
use sysdeck_compositor::reexports::calloop::{LoopHandle, LoopSignal};
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle};
use sysdeck_compositor::wayland::compositor::CompositorState;
use sysdeck_compositor::wayland::dmabuf::{DmabufState, ImportNotifier};
use sysdeck_compositor::wayland::output::OutputManagerState;
use sysdeck_compositor::wayland::selection::data_device::DataDeviceState;
use sysdeck_compositor::wayland::shell::wlr_layer::WlrLayerShellState;
use sysdeck_compositor::wayland::shell::xdg::XdgShellState;
use sysdeck_compositor::wayland::shell::xdg::decoration::XdgDecorationState;
use sysdeck_compositor::wayland::shm::ShmState;
use sysdeck_look::Colors;
use sysdeck_wm_tree::{Desktop, WindowId};

use crate::app::App;
use crate::bell::Bell;
use crate::buffers::BufferKinds;
use crate::capture::Capture;
use crate::clipboard::DataControl;
use crate::compat::Compat;
use crate::floating::Drag;
use crate::idle::Idle;
use crate::inhibit::Inhibit;
use crate::layers::layer_shell;
use crate::lock::Lock;
use crate::pointer::Extensions;
use crate::record::Confirm;
use crate::ruling::Ruling;
use crate::sandbox::Sandbox;
use crate::screen::{Latency, Pace};
use crate::shot::Shot;
use crate::sync::ExplicitSync;
use crate::tearing::Tearing;
use crate::toplevel_drag::ToplevelDrag;
use crate::toplevels::Toplevels;
use crate::touchpad::Touchpads;
use crate::veil::Veil;
use crate::wishes::Wishes;
use crate::wmconf::Loaded as WmConfFile;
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
    /// How long a frame takes to leave after an input and to be shown after it left.
    pub latency: Latency,
    pub layer_shell: WlrLayerShellState,
    pub workspaces: Workspaces,
    pub tearing: Tearing,
    pub ruling: Ruling,
    /// The shortcuts and the settings of the user's own, from `wm.conf`.
    pub wmconf: WmConfFile,
    /// The mice and touchpads, which get the settings of `wm.conf`.
    pub pointers: crate::pointers::Pointers,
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
    /// Waiting for the key that names a mark.
    pub marking: Option<crate::marking::Marking>,
    /// The touch screens plugged in: the seat offers touch while there is one.
    pub touch_screens: usize,
    /// Windows that have not drawn anything yet.
    pub unseen: HashSet<WindowId>,
    /// The floating window held with the pointer.
    pub drag: Option<Drag>,
    pub needs_redraw: bool,
    /// The HDR of a monitor changed on its own (the card refused its first frame): the file that says it
    /// is written again.
    pub hdr_changed: bool,
    /// What the programs commit, said at the end under `SYSDECK_WM_TIMINGS`.
    pub buffers: BufferKinds,
    /// How the window with the keyboard keeps pace with the screen, said with the above.
    pub pace: Pace,
    /// There is no host: we draw the pointer, and Super is the key of the shortcuts.
    pub bare: bool,
    pub cursor: CursorImageStatus,
    /// The console asked for with Ctrl+Alt+F1 to F12.
    pub switch_to: Option<i32>,
    pub touchpads: Touchpads,
    /// The screen each touch panel says it is part of.
    pub panels: crate::touch::Panels,
    /// A screenshot asked for and not yet taken.
    pub shot: Option<Shot>,
    /// The recorder, while there is one.
    pub recording: Option<Client>,
    /// What the recorder is told for the part of the screen that the user is choosing.
    pub pending_area: Option<Vec<OsString>>,
    /// The question about a recording that was asked for by file, while it is on the screen.
    pub confirm: Confirm,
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
            confirm: Confirm::new(events.clone()),
            idle: Idle::new(display, events),
            latency: Latency::new(),
            layer_shell: layer_shell(display),
            workspaces: Workspaces::new(display),
            tearing: Tearing::new(display),
            ruling: Ruling::default(),
            wmconf: WmConfFile::default(),
            pointers: Default::default(),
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
            marking: None,
            touch_screens: 0,
            unseen: HashSet::new(),
            drag: None,
            needs_redraw: true,
            hdr_changed: false,
            buffers: BufferKinds::default(),
            pace: Pace::default(),
            bare: false,
            cursor: CursorImageStatus::default_named(),
            switch_to: None,
            touchpads: Touchpads::default(),
            panels: crate::touch::Panels::default(),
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
}
