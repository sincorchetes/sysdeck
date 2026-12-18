//! What the protocols ask of the compositor.

use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::{PopupKind, find_popup_root_surface};
use smithay::input::dnd::{DnDGrab, DndGrabHandler, DndTarget, GrabType, Source};
use smithay::input::pointer::{CursorImageStatus, Focus};
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
use smithay::reexports::wayland_server::protocol::{
    wl_buffer, wl_output::WlOutput, wl_seat, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
};
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::{Logical, Point, Serial};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    CompositorClientState, CompositorHandler, CompositorState, add_pre_commit_hook, get_parent,
    is_sync_subsurface,
};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};
use smithay::wayland::selection::data_device::{
    DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler, set_data_device_focus,
};
use smithay::wayland::selection::primary_selection::{clear_primary_selection, set_primary_focus};
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::shm::{ShmBufferUserData, ShmHandler, ShmState};

use crate::budget::Thing;
use crate::client::ClientState;
use crate::scaled::Scaled;
use crate::state::State;
use crate::sync::wait_for_picture;
use crate::timing::ask_for_a_frame;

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
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(id) = self.window_of(&root) {
                if self.desktop.focused() == Some(id) {
                    self.buffers.count_focused(surface);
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

impl SelectionHandler for State {
    type SelectionUserData = ();

    // `primary-selection off` of `wm.conf`: what a program selects is not offered to the middle
    // button, so there is nothing to paste with it.
    fn new_selection(
        &mut self,
        target: SelectionTarget,
        source: Option<SelectionSource>,
        seat: Seat<Self>,
    ) {
        let off = self.wmconf.conf().behavior().primary_selection_off;
        if refuses_primary(target, source.is_some(), off) {
            clear_primary_selection(&self.display, &seat);
        }
    }
}

/// Whether a new selection is refused: one of the middle button that is not an end of a
/// selection, while the setting is off. Clearing is not refused (it would never end).
fn refuses_primary(target: SelectionTarget, has_source: bool, off: bool) -> bool {
    target == SelectionTarget::Primary && has_source && off
}

impl DataDeviceHandler for State {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.data_device
    }
}

impl DndGrabHandler for State {
    // A window carried by the drag stays where it is when the drag ends, however it ends.
    fn dropped(
        &mut self,
        _target: Option<DndTarget<'_, Self>>,
        _validated: bool,
        _seat: Seat<Self>,
        _location: Point<f64, Logical>,
    ) {
        self.finish_toplevel_drag();
    }

    fn cancelled(&mut self, _seat: Seat<Self>, _location: Point<f64, Logical>) {
        self.finish_toplevel_drag();
    }
}

impl WaylandDndGrabHandler for State {
    fn dnd_requested<S: Source>(
        &mut self,
        source: S,
        _icon: Option<WlSurface>,
        seat: Seat<Self>,
        serial: Serial,
        kind: GrabType,
    ) {
        let pointer = seat.get_pointer();
        let start = pointer.as_ref().and_then(|p| p.grab_start_data());
        match (kind, pointer, start) {
            (GrabType::Pointer, Some(pointer), Some(start)) => {
                let grab = DnDGrab::new_pointer(&self.display, start, source, seat);
                pointer.set_grab(self, grab, serial, Focus::Keep);
            }
            _ => source.cancel(),
        }
    }
}

impl OutputHandler for State {}

smithay::delegate_dispatch2!(State);

#[cfg(test)]
mod primary_tests {
    use super::*;

    #[test]
    fn only_a_new_selection_of_the_middle_button_is_refused_and_only_while_it_is_off() {
        use SelectionTarget::{Clipboard, Primary};
        assert!(refuses_primary(Primary, true, true));
        assert!(!refuses_primary(Primary, true, false));
        assert!(
            !refuses_primary(Primary, false, true),
            "clearing is let through"
        );
        assert!(
            !refuses_primary(Clipboard, true, true),
            "Ctrl+C is not touched"
        );
    }
}
