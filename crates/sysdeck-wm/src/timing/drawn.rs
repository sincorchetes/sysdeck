//! Whether what a surface shows now was on a screen drawn since it came. `fifo` lets a
//! program's next picture go once the one before had its turn, and a picture that no screen
//! was drawn with has not had it: let go at a refresh all the same, the picture after took its
//! place before anyone saw it. With a late draw on the Intel Arc laptop (2027-01-02) that was
//! 1726 of the 3580 pictures mpv brought in a minute.

use std::cell::{Cell, RefCell};

use sysdeck_compositor::reexports::wayland_server::backend::ObjectId;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::wayland::compositor::{SurfaceData, with_states};

use crate::buffers::buffer_id;

/// The buffer a surface held at its last commit, and whether no screen was drawn since it came.
#[derive(Default)]
struct Drawn {
    buffer: RefCell<Option<ObjectId>>,
    pending: Cell<bool>,
}

/// A surface committed: a buffer it did not hold before is yet to be drawn. One taken away
/// leaves nothing to see.
pub fn committed(surface: &WlSurface) {
    let buffer = buffer_id(surface);
    with_states(surface, |states| {
        states.data_map.insert_if_missing(Drawn::default);
        if let Some(record) = states.data_map.get::<Drawn>() {
            let before = record.buffer.replace(buffer.clone());
            if before != buffer {
                record.pending.set(buffer.is_some());
            }
        }
    });
}

/// A screen was drawn with the surface on it.
pub fn drawn(states: &SurfaceData) {
    if let Some(record) = states.data_map.get::<Drawn>() {
        record.pending.set(false);
    }
}

/// Whether the surface holds a buffer no screen was drawn with yet.
pub fn yet_to_be_drawn(states: &SurfaceData) -> bool {
    states
        .data_map
        .get::<Drawn>()
        .is_some_and(|record| record.pending.get())
}
