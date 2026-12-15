//! The colors of the user's profile: when they choose others in Settings, the bar and its menu
//! are drawn again with them.

use std::error::Error;

use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use sysdeck_core::bar_tray::{DEFAULT_OVERLAY_PERCENT, TrayPosition};
use sysdeck_core::config::Store;
use sysdeck_look::Watch;

use super::Bar;
use crate::indicators;

/// How the tray looks, from the configuration of the user: the badges half the icon and the
/// icons on the right if nothing is chosen, or if the file cannot be read.
pub fn tray_look() -> (u8, TrayPosition) {
    let default = (DEFAULT_OVERLAY_PERCENT, TrayPosition::default());
    Store::of_user().map_or(default, |store| {
        let tray = store.load().config.bar_tray;
        (tray.overlay(), tray.position())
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
        // The same file says how large the badges are and where the icons go.
        indicators::apply(bar, indicators::chosen());
        let (size, position) = tray_look();
        if (size, position) != (bar.painter.overlay_percent, bar.painter.position) {
            bar.painter.overlay_percent = size;
            bar.painter.position = position;
            bar.changed();
        }
        Ok(PostAction::Continue)
    })?;
    Ok(())
}
