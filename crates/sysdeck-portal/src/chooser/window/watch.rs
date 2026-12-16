//! Looking at whether the program took its request back, only while one is open: a timer that
//! runs with nothing asked wakes the portal four times a second for nothing.

use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};

use super::{LOOK_AGAIN, Window};

impl Window {
    /// Starts looking, unless it already is. It ends by itself when nothing is asked any more,
    /// and the next request starts it again.
    pub(super) fn watch_withdrawal(&mut self) {
        if self.watch.is_some() {
            return;
        }
        let timer = Timer::from_duration(LOOK_AGAIN);
        self.watch = self
            .loop_handle
            .insert_source(timer, |_, _, window| {
                window.drop_if_withdrawn();
                if window.current.is_some() {
                    return TimeoutAction::ToDuration(LOOK_AGAIN);
                }
                window.watch = None;
                TimeoutAction::Drop
            })
            .ok();
    }
}
