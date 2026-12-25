//! The small windows of sysdeck that float in the middle: the launcher (`sysdeck-window
//! --apps`), the session menu (`sysdeck-window --power`) and the panels that the bar opens for its
//! indicators (`sysdeck-window --panel wifi`). The key of the first two opens each, and closes it
//! again instead of opening a second one.

use std::ffi::{OsStr, OsString};

use sysdeck_compositor::desktop::Window;
use sysdeck_compositor::wayland::compositor::with_states;
use sysdeck_compositor::wayland::shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData};

use crate::state::State;

/// The name the launcher gives its window.
const LAUNCHER: &str = "sysdeck-apps";
/// The name the session menu gives its window.
const SESSION: &str = "sysdeck-power";

fn app_id(top: &ToplevelSurface) -> Option<String> {
    with_states(top.wl_surface(), |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>();
        data.and_then(|data| data.lock().ok())
            .and_then(|data| data.app_id.clone())
    })
}

/// The names that the panels opened by the bar, and the calculator, give their windows
/// (`sysdeck-window --panel`). The files are not here: they tile like any other program.
const PANELS: [&str; 7] = [
    "sysdeck-wifi",
    "sysdeck-vpn",
    "sysdeck-ethernet",
    "sysdeck-audio",
    "sysdeck-bluetooth",
    "sysdeck-backups",
    "sysdeck-calc",
];

fn is_small(id: &str) -> bool {
    id == LAUNCHER || id == SESSION || PANELS.contains(&id)
}

/// Any program can take the name: all it gets by it is to float.
pub fn is_launcher(top: &ToplevelSurface) -> bool {
    app_id(top).is_some_and(|id| is_small(&id))
}

/// The size asked of a small window on a screen of this width and height. The launcher takes two
/// fifths and half of it, neither too small to read nor stretched across a large one; the menu,
/// six lines, takes less; a panel, with its lists and forms, takes more.
pub fn size(top: &ToplevelSurface, width: u32, height: u32) -> (i32, i32) {
    size_for(app_id(top).as_deref(), width, height)
}

fn size_for(id: Option<&str>, width: u32, height: u32) -> (i32, i32) {
    match id {
        Some(SESSION) => fit(width, height, (360, 260), (360, 260)),
        Some(id) if PANELS.contains(&id) => fit(width, height, (640, 420), (1100, 720)),
        _ => fit(width, height, (480, 360), (960, 720)),
    }
}

fn fit(width: u32, height: u32, least: (u32, u32), most: (u32, u32)) -> (i32, i32) {
    let side = |screen: u32, share: u32, least: u32, most: u32| {
        let wanted = share.clamp(least, most).min(screen);
        i32::try_from(wanted).unwrap_or(i32::MAX)
    };
    (
        side(width, (width / 5).saturating_mul(2), least.0, most.0),
        side(height, height / 2, least.1, most.1),
    )
}

impl State {
    /// Closes the launcher if it is in sight; else opens one, closing one left on another
    /// workspace.
    pub fn toggle_launcher(&self) {
        self.toggle_small_window(LAUNCHER, "--apps");
    }

    /// The same for the session menu.
    pub fn toggle_session_menu(&self) {
        self.toggle_small_window(SESSION, "--power");
    }

    fn toggle_small_window(&self, name: &str, flag: &str) {
        let open = self.windows.values().find_map(|window| {
            window
                .toplevel()
                .filter(|top| app_id(top).is_some_and(|id| id == name))
                .map(|top| (window, top))
        });
        let in_sight = |window: &Window| self.space.elements().any(|shown| shown == window);
        if let Some((window, top)) = open {
            top.send_close();
            if in_sight(window) {
                return;
            }
        }
        self.start(OsStr::new("sysdeck-window"), &[OsString::from(flag)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_grows_with_the_screen_between_its_bounds() {
        assert_eq!(fit(1920, 1080, (480, 360), (960, 720)), (768, 540));
        assert_eq!(fit(2560, 1440, (480, 360), (960, 720)), (960, 720));
        assert_eq!(fit(3840, 2160, (480, 360), (960, 720)), (960, 720));
        assert_eq!(fit(1024, 600, (480, 360), (960, 720)), (480, 360));
        // Never larger than the screen.
        assert_eq!(fit(320, 200, (480, 360), (960, 720)), (320, 200));
    }

    #[test]
    fn the_menu_is_the_same_small_size_on_any_screen() {
        for (width, height) in [(1280, 720), (1920, 1080), (3840, 2160)] {
            assert_eq!(fit(width, height, (360, 260), (360, 260)), (360, 260));
        }
    }

    #[test]
    fn the_panels_of_the_bar_float_like_the_launcher_and_any_other_name_does_not() {
        for id in PANELS {
            assert!(is_small(id), "{id}");
        }
        assert!(is_small(LAUNCHER) && is_small(SESSION));
        for id in ["sysdeck", "sysdeck-terminal", "sysdeck-wifi2", "wifi", ""] {
            assert!(!is_small(id), "{id:?}");
        }
    }

    #[test]
    fn a_panel_is_larger_than_the_launcher_and_the_menu_stays_small() {
        assert_eq!(size_for(Some("sysdeck-wifi"), 1920, 1080), (768, 540));
        assert_eq!(size_for(Some("sysdeck-audio"), 3840, 2160), (1100, 720));
        assert_eq!(size_for(Some("sysdeck-apps"), 3840, 2160), (960, 720));
        assert_eq!(size_for(Some("sysdeck-power"), 3840, 2160), (360, 260));
        assert_eq!(size_for(None, 1920, 1080), (768, 540));
        // Never larger than the screen.
        assert_eq!(size_for(Some("sysdeck-vpn"), 500, 300), (500, 300));
    }
}
