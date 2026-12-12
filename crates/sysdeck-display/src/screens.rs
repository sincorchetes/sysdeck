//! The monitors, asked of `sysdeck-wm` through files (`docs/design/desktop.md`). A change is on
//! trial until it is confirmed, and only then saved.

use std::sync::Arc;

use model::Compositor;

pub mod draw;
mod form;
pub mod job;
pub mod model;
pub mod own;
pub mod state;
#[cfg(test)]
pub mod testing;

/// The compositor of this session, if it is one whose monitors can be set.
pub fn of_session() -> Option<Arc<dyn Compositor>> {
    // Tests bring one of their own, even when they run under one.
    if cfg!(test) {
        return None;
    }
    own::SysdeckWm::of_session().map(|wm| Arc::new(wm) as Arc<dyn Compositor>)
}
