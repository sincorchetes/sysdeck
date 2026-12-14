//! The colors of the user's profile: when they choose others in Settings, the bar and its menu
//! are drawn again with them.

use std::error::Error;

use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use sysdeck_core::bar_tray::DEFAULT_OVERLAY_PERCENT;
use sysdeck_core::config::Store;
use sysdeck_look::Watch;

use super::Bar;

/// How large the badge of an icon of the tray is, from the configuration of the user: half the
/// icon if nothing is chosen, or if the file cannot be read.
pub fn overlay_percent() -> u8 {
    Store::of_user().map_or(DEFAULT_OVERLAY_PERCENT, |store| {
        store.load().config.bar_tray.overlay()
    })
}

/// Redraws when the user chooses other colors. With nothing to watch they stay as they were
/// at the start.
pub fn follow(events: &LoopHandle<'static, Bar>) -> Result<(), Box<dyn Error>> {
    let watch = match Watch::of_user() {
        Ok(watch) => watch,
        Err(error) => {
            eprintln!("sysdeck-bar: the colors will not follow a change: {error}");
            return Ok(());
        }
    };
    let source = Generic::new(watch, Interest::READ, Mode::Level);
    events.insert_source(source, |_, watch, bar| {
        if let Some(colors) = watch.changed() {
            bar.painter.colors = colors;
            bar.changed();
        }
        // The same file says how large the badges are.
        let size = overlay_percent();
        if size != bar.painter.overlay_percent {
            bar.painter.overlay_percent = size;
            bar.changed();
        }
        Ok(PostAction::Continue)
    })?;
    Ok(())
}
