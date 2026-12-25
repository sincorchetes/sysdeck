//! The list of windows (`ext-foreign-toplevel-list`) and the sources of capture made of one
//! (`ext-foreign-toplevel-image-capture-source`): offered only to the programs of the session
//! that may see the screen, the portal and the recorder, which ask the user. A window has a
//! handle that lives as long as it does; what a program says it is called is cut.

use std::collections::HashMap;

use sysdeck_compositor::reexports::wayland_server::DisplayHandle;
use sysdeck_compositor::wayland::compositor::with_states;
use sysdeck_compositor::wayland::foreign_toplevel_list::{
    ForeignToplevelHandle, ForeignToplevelListHandler, ForeignToplevelListState,
};
use sysdeck_compositor::wayland::image_capture_source::{
    ImageCaptureSource, ToplevelCaptureSourceHandler, ToplevelCaptureSourceState,
};
use sysdeck_compositor::wayland::shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData};
use sysdeck_monitors::Folders;
use sysdeck_monitors::record::{self, Window};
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

    /// Whether a window has this identifier: a request may name any, and only what is there is done.
    pub fn has_identifier(&self, identifier: &str) -> bool {
        self.handles
            .values()
            .any(|handle| handle.identifier() == identifier)
    }

    /// The window that has this identifier, if it is still there.
    pub fn window_with_identifier(&self, identifier: &str) -> Option<WindowId> {
        self.handles
            .iter()
            .find(|(_, handle)| handle.identifier() == identifier)
            .map(|(window, _)| *window)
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
        self.tell_windows();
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
        self.tell_windows();
    }

    /// A window was closed: those that may see the list are told, and a capture of it ends.
    pub fn forget_window(&mut self, window: WindowId) {
        if let Some(handle) = self.toplevels.handles.remove(&window) {
            self.toplevels.list.remove_toplevel(&handle);
            self.tell_windows();
        }
    }

    /// Writes the windows there are, for the bar to offer them to record: the identifier a
    /// request names each by and its title, in the order they were opened. Only the user can
    /// read the file, and it is only written when it says something else.
    fn tell_windows(&self) {
        if let Some(folders) = self.wishes.folders() {
            self.tell_windows_in(folders);
        }
    }

    pub(crate) fn tell_windows_in(&self, folders: &Folders) {
        let mut open: Vec<_> = self.toplevels.handles.iter().collect();
        open.sort_by_key(|(window, _)| window.0);
        let windows: Vec<Window> = open
            .into_iter()
            .map(|(_, handle)| Window {
                id: handle.identifier(),
                app_id: handle.app_id(),
                title: handle.title(),
            })
            .collect();
        if let Err(error) = record::tell_windows(folders, &windows) {
            eprintln!("sysdeck-wm: could not tell the windows: {error}");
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
