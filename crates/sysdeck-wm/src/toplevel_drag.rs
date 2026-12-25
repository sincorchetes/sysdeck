//! `xdg-toplevel-drag`: a program that is dragging something with the mouse (the tab of a
//! browser) attaches a window to the drag, and the window follows the pointer until the drag is
//! let go, where it stays, floating. `sysdeck_compositor` has no such protocol, so it is written here.
//!
//! A window that is attached does not take part in the choice of what is under the pointer
//! (the protocol says so): that is what lets the program tell that the tab is over the strip of
//! tabs of another window and dock it there.

use sysdeck_compositor::reexports::wayland_protocols::xdg::toplevel_drag::v1::server::xdg_toplevel_drag_manager_v1::{
    self, XdgToplevelDragManagerV1,
};
use sysdeck_compositor::reexports::wayland_protocols::xdg::toplevel_drag::v1::server::xdg_toplevel_drag_v1::{
    self, XdgToplevelDragV1,
};
use sysdeck_compositor::reexports::wayland_server::backend::{ClientId, ObjectId};
use sysdeck_compositor::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource};
use sysdeck_compositor::utils::{Logical, Point};
use sysdeck_compositor::wayland::{Dispatch2, GlobalDispatch2};
use sysdeck_wm_tree::{Rect, WindowId};

use crate::state::State;

/// How far from the pointer the window may be put: what a program says is a hint.
const MOST_OFFSET: i32 = 16_384;

pub struct Global;
pub struct Manager;
pub struct Drag;

/// The window that follows the pointer, and where it is held.
struct Carried {
    window: WindowId,
    offset: (i32, i32),
    /// The object of the program that made the drag, to know when it is gone.
    drag: Option<ObjectId>,
}

pub struct ToplevelDrag {
    carried: Option<Carried>,
}

impl ToplevelDrag {
    pub fn new(display: &DisplayHandle) -> Self {
        display.create_global::<State, XdgToplevelDragManagerV1, _>(1, Global);
        Self { carried: None }
    }

    /// The window that follows the pointer now, if one does.
    pub fn window(&self) -> Option<WindowId> {
        self.carried.as_ref().map(|carried| carried.window)
    }
}

/// Where the window goes with the pointer at `at` and held at `offset`.
fn placed(area: Rect, at: Point<f64, Logical>, offset: (i32, i32)) -> Rect {
    // A conversion from a float saturates.
    Rect {
        x: (at.x as i32).saturating_sub(offset.0),
        y: (at.y as i32).saturating_sub(offset.1),
        ..area
    }
}

impl State {
    /// The window of the drag, if it still is one and the pointer has it: nothing else is
    /// moved with the pointer.
    pub fn carry_dragged(&mut self, at: Point<f64, Logical>) {
        let Some(carried) = &self.toplevel_drag.carried else {
            return;
        };
        let (window, offset) = (carried.window, carried.offset);
        let Some(area) = self.desktop.floating_area(window) else {
            return;
        };
        // Before it has drawn it has no size to follow with: it is put in place when it has.
        if area.width == 0 {
            return;
        }
        self.desktop
            .set_floating_area(window, placed(area, at, offset));
        self.arrange();
    }

    /// The drag ended, dropped or cancelled: the window stays where it is, with the keyboard.
    pub fn finish_toplevel_drag(&mut self) {
        let Some(carried) = self.toplevel_drag.carried.take() else {
            return;
        };
        if self.desktop.focus_window(carried.window) {
            self.arrange();
        }
    }

    /// A window that is gone is not carried any more.
    pub fn forget_dragged(&mut self, window: WindowId) {
        if self.toplevel_drag.window() == Some(window) {
            self.toplevel_drag.carried = None;
        }
    }

    fn attach_to_drag(&mut self, drag: Option<ObjectId>, window: WindowId, offset: (i32, i32)) {
        // Only while the pointer is held by a drag: a window cannot be made to follow it
        // otherwise.
        let held = self
            .seat
            .get_pointer()
            .is_some_and(|pointer| pointer.is_grabbed());
        if held {
            self.hold_window(drag, window, offset);
        }
    }

    /// The window floats, if it did not, and is carried by the drag from now on.
    fn hold_window(&mut self, drag: Option<ObjectId>, window: WindowId, offset: (i32, i32)) {
        if self.desktop.floating_area(window).is_none() {
            self.desktop.float(window, Rect::default());
        }
        self.fit_floating(window);
        self.toplevel_drag.carried = Some(Carried {
            window,
            offset,
            drag,
        });
        self.arrange();
    }
}

impl GlobalDispatch2<XdgToplevelDragManagerV1, State> for Global {
    fn bind(
        &self,
        _state: &mut State,
        _display: &DisplayHandle,
        _client: &Client,
        resource: New<XdgToplevelDragManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, Manager);
    }
}

impl Dispatch2<XdgToplevelDragManagerV1, State> for Manager {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _manager: &XdgToplevelDragManagerV1,
        request: xdg_toplevel_drag_manager_v1::Request,
        _display: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        // The source is only the program's way to name the drag: what is dragged is the
        // pointer's.
        if let xdg_toplevel_drag_manager_v1::Request::GetXdgToplevelDrag { id, .. } = request {
            data_init.init(id, Drag);
        }
    }
}

impl Dispatch2<XdgToplevelDragV1, State> for Drag {
    fn request(
        &self,
        state: &mut State,
        client: &Client,
        drag: &XdgToplevelDragV1,
        request: xdg_toplevel_drag_v1::Request,
        _display: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        let xdg_toplevel_drag_v1::Request::Attach {
            toplevel,
            x_offset,
            y_offset,
        } = request
        else {
            return;
        };
        // Only a window of the program that drags.
        let window = state.windows.iter().find_map(|(id, window)| {
            let top = window.toplevel()?;
            (top.xdg_toplevel() == &toplevel && top.wl_surface().client().as_ref() == Some(client))
                .then_some(*id)
        });
        let offset = (
            x_offset.clamp(-MOST_OFFSET, MOST_OFFSET),
            y_offset.clamp(-MOST_OFFSET, MOST_OFFSET),
        );
        if let Some(window) = window {
            state.attach_to_drag(Some(drag.id()), window, offset);
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, drag: &XdgToplevelDragV1) {
        if state
            .toplevel_drag
            .carried
            .as_ref()
            .is_some_and(|carried| carried.drag.as_ref() == Some(&drag.id()))
        {
            state.toplevel_drag.carried = None;
        }
    }
}

#[cfg(test)]
mod tests;
