//! Whether the screen is being seen, which the compositor says in the folder of the session
//! (`sysdeck_monitors::capture`): the bar shows it for as long as it is so.

use std::env;
use std::error::Error;

use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use sysdeck_monitors::{Folders, Watch, capture};

use crate::screen::Bar;

/// Tells the bar when a program starts or stops seeing the screen. Where the folder of the
/// session cannot be watched nothing is shown, and the bar says so once.
pub fn follow(events: &LoopHandle<'static, Bar>, bar: &mut Bar) -> Result<(), Box<dyn Error>> {
    let Some(display) = env::var_os("WAYLAND_DISPLAY") else {
        return Ok(());
    };
    let Some(folders) = Folders::of_user(&display) else {
        return Ok(());
    };
    let watch = match Watch::of(&folders) {
        Ok(watch) => watch,
        Err(error) => {
            eprintln!("sysdeck-bar: it will not say that the screen is seen: {error}");
            return Ok(());
        }
    };
    bar.seen(capture::open(&folders) > 0);
    let source = Generic::new(watch, Interest::READ, Mode::Level);
    events.insert_source(source, move |_, watch, bar| {
        watch.taken();
        bar.seen(capture::open(&folders) > 0);
        Ok(PostAction::Continue)
    })?;
    Ok(())
}
