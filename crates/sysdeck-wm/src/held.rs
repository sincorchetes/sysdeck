//! A window held with the pointer asks its program for one size at a time.

use sysdeck_compositor::desktop::Window;
use sysdeck_compositor::utils::{Logical, Size};
use sysdeck_compositor::wayland::compositor::with_states;
use sysdeck_compositor::wayland::shell::xdg::XdgToplevelSurfaceData;
use sysdeck_wm_tree::WindowId;

use crate::state::State;

impl State {
    /// A drag moves faster than a program draws: one size is asked at a time, and the
    /// latest waits for the answer.
    pub(crate) fn ask_during_drag(&mut self, window: WindowId, size: Size<i32, Logical>) {
        if let Some(drag) = &mut self.drag {
            drag.wanted = Some(size);
        }
        self.ask_wanted(window);
    }

    /// Asks the size that waited, once the program has answered the one before.
    pub(crate) fn ask_wanted(&mut self, window: WindowId) {
        if self.waiting_for_answer(window) {
            return;
        }
        // Any window commits during a drag, but the size waiting is the held one's.
        let wanted = self
            .drag
            .as_mut()
            .filter(|drag| drag.window == window)
            .and_then(|drag| drag.wanted.take());
        if let Some(size) = wanted {
            self.ask_size(window, size);
            if let Some(drag) = &mut self.drag {
                drag.probe.asked();
            }
        }
    }

    /// Lets go of the window held, asking the last size wanted.
    pub fn end_drag(&mut self) {
        if let Some(window) = self.drag.as_ref().map(|drag| drag.window) {
            self.ask_wanted(window);
        }
        let drag = self.drag.take();
        if let Some(drag) = &drag {
            drag.probe.report();
        }
        if let Some(window) = drag.map(|drag| drag.window) {
            self.fit_floating(window);
            self.arrange();
        }
    }

    fn waiting_for_answer(&self, window: WindowId) -> bool {
        let Some(top) = self.windows.get(&window).and_then(Window::toplevel) else {
            return false;
        };
        with_states(top.wl_surface(), |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .is_some_and(|data| {
                    data.lock()
                        .is_ok_and(|data| !data.pending_configures().is_empty())
                })
        })
    }
}
