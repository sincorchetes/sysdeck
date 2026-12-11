//! The launcher: `sysdeck-window --apps`, a small window that floats in the middle. Its key
//! opens it, and closes it again instead of opening a second one.

use std::ffi::{OsStr, OsString};

use smithay::desktop::Window;
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData};

use crate::state::State;

/// The name the launcher gives its window.
const APP_ID: &str = "sysdeck-apps";

/// Any program can take the name: all it gets by it is to float.
pub fn is_launcher(top: &ToplevelSurface) -> bool {
    with_states(top.wl_surface(), |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>();
        data.and_then(|data| data.lock().ok())
            .is_some_and(|data| data.app_id.as_deref() == Some(APP_ID))
    })
}

/// The size asked of the launcher on a screen of this width and height: two fifths and half
/// of it, neither too small to read nor stretched across a large one.
pub fn size(width: u32, height: u32) -> (i32, i32) {
    let side = |screen: u32, share: u32, least: u32, most: u32| {
        let wanted = share.clamp(least, most).min(screen);
        i32::try_from(wanted).unwrap_or(i32::MAX)
    };
    (
        side(width, (width / 5).saturating_mul(2), 480, 960),
        side(height, height / 2, 360, 720),
    )
}

impl State {
    /// Closes the launcher if it is in sight; else opens one, closing one left on another
    /// workspace.
    pub fn toggle_launcher(&self) {
        let open = self.windows.values().find_map(|window| {
            window
                .toplevel()
                .filter(|top| is_launcher(top))
                .map(|top| (window, top))
        });
        let in_sight = |window: &Window| self.space.elements().any(|shown| shown == window);
        if let Some((window, top)) = open {
            top.send_close();
            if in_sight(window) {
                return;
            }
        }
        self.start(OsStr::new("sysdeck-window"), &[OsString::from("--apps")]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_grows_with_the_screen_between_its_bounds() {
        assert_eq!(size(1920, 1080), (768, 540));
        assert_eq!(size(2560, 1440), (960, 720));
        assert_eq!(size(3840, 2160), (960, 720));
        assert_eq!(size(1024, 600), (480, 360));
        // Never larger than the screen.
        assert_eq!(size(320, 200), (320, 200));
    }
}
