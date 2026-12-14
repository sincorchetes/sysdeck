//! The list of windows (`ext-foreign-toplevel-list`) and the sources of capture made of one
//! (`ext-foreign-toplevel-image-capture-source`): offered only to the programs of the session
//! that may see the screen, the portal and the recorder, which ask the user. A window has a
//! handle that lives as long as it does; what a program says it is called is cut.

use std::collections::HashMap;

use smithay::reexports::wayland_server::DisplayHandle;
use smithay::wayland::compositor::with_states;
use smithay::wayland::foreign_toplevel_list::{
    ForeignToplevelHandle, ForeignToplevelListHandler, ForeignToplevelListState,
};
use smithay::wayland::image_capture_source::{
    ImageCaptureSource, ToplevelCaptureSourceHandler, ToplevelCaptureSourceState,
};
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData};
use sysdeck_wm_tree::WindowId;

use crate::capture::may_see;
use crate::state::State;

/// The longest title or name of a program that is passed on.
const LONGEST: usize = 256;

pub struct Toplevels {
    list: ForeignToplevelListState,
    // Held so the global stays announced.
    _sources: ToplevelCaptureSourceState,
    /// What each window is to those that may see the list: a handle must be held to be alive.
    handles: HashMap<WindowId, ForeignToplevelHandle>,
}

impl Toplevels {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            list: ForeignToplevelListState::new_with_filter::<State>(display, may_see),
            _sources: ToplevelCaptureSourceState::new_with_filter::<State, _>(display, may_see),
            handles: HashMap::new(),
        }
    }

    /// A window with its handle, which those that may see the list are told of.
    pub fn open(
        &mut self,
        window: WindowId,
        title: String,
        app_id: String,
    ) -> ForeignToplevelHandle {
        let handle = self.list.new_toplevel::<State>(title, app_id);
        handle.send_done();
        self.handles.insert(window, handle.clone());
        handle
    }

    /// The window that a handle of the list is of, if it is still there.
    pub fn window_of(&self, handle: &ForeignToplevelHandle) -> Option<WindowId> {
        self.handles
            .iter()
            .find(|(_, own)| own.matches(handle))
            .map(|(id, _)| *id)
    }

    /// The handle of a window, which gives its identifier.
    pub fn handle_of(&self, window: WindowId) -> Option<&ForeignToplevelHandle> {
        self.handles.get(&window)
    }
}

/// Whether what a window is called, as `(title, program)`, is other than it was told: only
/// then is it told again.
pub fn renamed(told: (&str, &str), now: (&str, &str)) -> bool {
    told != now
}

/// What a program calls a window and itself, without what cannot be shown and not too long.
pub fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(LONGEST)
        .collect()
}

/// The title and the name of the program of a window, as it said them.
pub fn names(top: &ToplevelSurface) -> (String, String) {
    with_states(top.wl_surface(), |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>();
        let data = data.and_then(|data| data.lock().ok());
        let title = data.as_ref().and_then(|data| data.title.clone());
        let app_id = data.and_then(|data| data.app_id.clone());
        (
            clean(&title.unwrap_or_default()),
            clean(&app_id.unwrap_or_default()),
        )
    })
}

impl State {
    /// A window was opened: those that may see the list are told.
    pub fn announce_window(&mut self, window: WindowId, top: &ToplevelSurface) {
        let (title, app_id) = names(top);
        self.toplevels.open(window, title, app_id);
    }

    /// What a window is called changed: it is told again.
    pub fn rename_window(&mut self, top: &ToplevelSurface) {
        let Some(window) = self.window_of(top.wl_surface()) else {
            return;
        };
        let Some(handle) = self.toplevels.handles.get(&window) else {
            return;
        };
        let (title, app_id) = names(top);
        if !renamed((&handle.title(), &handle.app_id()), (&title, &app_id)) {
            return;
        }
        handle.send_title(&title);
        handle.send_app_id(&app_id);
        handle.send_done();
    }

    /// A window was closed: those that may see the list are told, and a capture of it ends.
    pub fn forget_window(&mut self, window: WindowId) {
        if let Some(handle) = self.toplevels.handles.remove(&window) {
            self.toplevels.list.remove_toplevel(&handle);
        }
    }
}

impl ForeignToplevelListHandler for State {
    fn foreign_toplevel_list_state(&mut self) -> &mut ForeignToplevelListState {
        &mut self.toplevels.list
    }
}

impl ToplevelCaptureSourceHandler for State {
    fn toplevel_capture_source_state(&mut self) -> &mut ToplevelCaptureSourceState {
        &mut self.toplevels._sources
    }

    fn toplevel_source_created(
        &mut self,
        source: ImageCaptureSource,
        toplevel: ForeignToplevelHandle,
    ) {
        source
            .user_data()
            .insert_if_missing_threadsafe(|| toplevel.downgrade());
    }
}

#[cfg(test)]
mod tests;
