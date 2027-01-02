//! What the protocols ask of the compositor.

use std::time::Instant;

use sysdeck_compositor::backend::renderer::utils::on_commit_buffer_handler;
use sysdeck_compositor::desktop::{PopupKind, find_popup_root_surface};
use sysdeck_compositor::input::pointer::CursorImageStatus;
use sysdeck_compositor::input::{Seat, SeatHandler, SeatState};
use sysdeck_compositor::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
use sysdeck_compositor::reexports::wayland_server::protocol::{
    wl_buffer, wl_output::WlOutput, wl_seat, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
};
use sysdeck_compositor::reexports::wayland_server::{Client, Resource};
use sysdeck_compositor::utils::Serial;
use sysdeck_compositor::wayland::buffer::BufferHandler;
use sysdeck_compositor::wayland::compositor::{
    CompositorClientState, CompositorHandler, CompositorState, add_pre_commit_hook, get_parent,
    is_sync_subsurface,
};
use sysdeck_compositor::wayland::output::OutputHandler;
use sysdeck_compositor::wayland::selection::data_device::set_data_device_focus;
use sysdeck_compositor::wayland::selection::primary_selection::set_primary_focus;
use sysdeck_compositor::wayland::shell::xdg::decoration::XdgDecorationHandler;
use sysdeck_compositor::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
};
use sysdeck_compositor::wayland::dmabuf::get_dmabuf;
use sysdeck_compositor::wayland::shm::{ShmBufferUserData, ShmHandler, ShmState};

use crate::budget::Thing;
use crate::buffers::buffer_id;
use crate::client::ClientState;
use crate::scaled::Scaled;
use crate::state::State;
use crate::sync::wait_for_picture;
use crate::timing::{ask_for_a_frame, drawn};

mod selection;

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }

    // Every client is inserted by us with a `ClientState`: there is no other way in.
    #[allow(clippy::expect_used)]
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("a client without its state")
            .compositor
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        self.count_for(surface, Thing::Surface);
        add_pre_commit_hook::<Self, _>(surface, ask_for_a_frame);
        add_pre_commit_hook::<Self, _>(surface, wait_for_picture);
    }

    fn destroyed(&mut self, surface: &WlSurface) {
        self.discount_for(surface, Thing::Surface);
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.buffers.count(surface);
        drawn::committed(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(id) = self.window_of(&root) {
                if self.desktop.focused() == Some(id) {
                    self.buffers.count_focused(surface);
                    self.pace.committed(buffer_id(surface), Instant::now());
                }
                self.committed(id);
            }
        }
        self.popups.commit(surface);
        self.committed_layer(surface);
        if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface)
            && !popup.is_initial_configure_sent()
            && let Err(error) = popup.send_configure()
        {
            eprintln!("sysdeck-wm: a popup could not be configured: {error}");
        }
        self.needs_redraw = true;
    }
}

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.add_window(surface);
    }

    // There is one screen, whatever was asked for.
    fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<WlOutput>) {
        self.ask_fullscreen(&surface, true);
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.ask_fullscreen(&surface, false);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.remove_window(surface.wl_surface());
    }

    fn title_changed(&mut self, surface: ToplevelSurface) {
        self.rename_window(&surface);
        self.needs_redraw = true;
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        self.rename_window(&surface);
    }

    fn new_popup(&mut self, popup: PopupSurface, positioner: PositionerState) {
        self.count_for(popup.wl_surface(), Thing::Popup);
        popup.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.keep_on_screen(&popup);
        let popup = PopupKind::Xdg(popup);
        if find_popup_root_surface(&popup).is_ok()
            && let Err(error) = self.popups.track_popup(popup)
        {
            eprintln!("sysdeck-wm: a popup was refused: {error}");
        }
    }

    fn popup_destroyed(&mut self, popup: PopupSurface) {
        self.discount_for(popup.wl_surface(), Thing::Popup);
    }

    fn reposition_request(&mut self, popup: PopupSurface, positioner: PositionerState, token: u32) {
        popup.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.keep_on_screen(&popup);
        popup.send_repositioned(token);
        self.needs_redraw = true;
    }

    // There is one seat, ours.
    fn grab(&mut self, popup: PopupSurface, _seat: wl_seat::WlSeat, serial: Serial) {
        self.grab_for(popup, serial);
    }
}

/// The compositor draws the frames: a client that asks to draw its own is told no.
impl XdgDecorationHandler for State {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        server_side(&toplevel);
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: Mode) {
        server_side(&toplevel);
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        server_side(&toplevel);
    }

    fn decoration_destroyed(&mut self, _toplevel: ToplevelSurface) {}
}

fn server_side(toplevel: &ToplevelSurface) {
    toplevel.with_pending_state(|state| state.decoration_mode = Some(Mode::ServerSide));
    if toplevel.is_initial_configure_sent() {
        toplevel.send_pending_configure();
    }
}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, buffer: &wl_buffer::WlBuffer) {
        // Only those that were counted when they were made: shared memory and dmabuf.
        if buffer.data::<ShmBufferUserData>().is_some() || get_dmabuf(buffer).is_ok() {
            self.discount_for(buffer, Thing::Buffer);
        }
    }
}

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }

    fn pool_created(&mut self, pool: &WlShmPool) {
        self.count_for(pool, Thing::Pool);
    }

    fn pool_destroyed(&mut self, pool: &WlShmPool) {
        self.discount_for(pool, Thing::Pool);
    }

    fn shm_buffer_created(&mut self, buffer: &wl_buffer::WlBuffer) {
        self.count_for(buffer, Thing::Buffer);
    }
}

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = Scaled;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    // The host draws the pointer while we are a window inside it.
    // Nested, the host draws its own pointer; on the bare screen we draw this.
    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        self.cursor = image;
        self.needs_redraw |= self.bare;
    }

    // The clipboard is offered only to the client with the keyboard.
    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|surface| self.display.get_client(surface.id()).ok());
        set_data_device_focus(&self.display, seat, client.clone());
        set_primary_focus(&self.display, seat, client);
    }
}

impl OutputHandler for State {}

sysdeck_compositor::delegate_dispatch2!(State);
