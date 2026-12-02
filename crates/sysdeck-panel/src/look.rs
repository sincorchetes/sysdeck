//! How sysdeck looks apart from its colors (see [`crate::palette`]): the icons of the module
//! list can be plain letters, for a console whose font has no icons. It is chosen once at
//! start and when the user changes it; the shell asks here when it draws.

use std::sync::atomic::{AtomicBool, Ordering};

static ASCII_ICONS: AtomicBool = AtomicBool::new(false);

/// Whether the icons are plain letters.
pub fn ascii_icons() -> bool {
    ASCII_ICONS.load(Ordering::Relaxed)
}

pub fn use_ascii_icons(on: bool) {
    ASCII_ICONS.store(on, Ordering::Relaxed);
}
