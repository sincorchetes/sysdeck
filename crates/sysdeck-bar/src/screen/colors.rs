//! The colors of the user's profile: when they choose others in Settings, the bar and its menu
//! are drawn again with them.

use std::error::Error;

use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use sysdeck_look::Watch;

use super::Bar;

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
        Ok(PostAction::Continue)
    })?;
    Ok(())
}
