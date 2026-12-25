//! Darker over the monitors that have no backlight, when the session service says the lock is
//! about to come (see `sysdeck_monitors::dim`). The screen built into the machine is dimmed by
//! its backlight, so it is left alone here. The first key or move of the pointer lifts it, with
//! no word from anybody: the file still being there does not bring it back.

use sysdeck_monitors::{dim, is_built_in};

use crate::state::State;
use crate::wishes::Wishes;

/// How much of what is under is hidden: black, seven parts in ten.
pub const COLOR: [f32; 4] = [0.0, 0.0, 0.0, 0.7];

#[derive(Default)]
pub struct Veil {
    on: bool,
    /// The request that put it on, so that the same one is not obeyed twice.
    seen: Option<u64>,
}

impl Veil {
    /// What the file says now. True if what is drawn changes.
    pub fn follow(&mut self, asked: Option<u64>) -> bool {
        match asked {
            None => {
                self.seen = None;
                std::mem::replace(&mut self.on, false)
            }
            Some(request) if self.seen == Some(request) => false,
            Some(request) => {
                self.seen = Some(request);
                !std::mem::replace(&mut self.on, true)
            }
        }
    }

    /// Somebody is there. True if it was on.
    pub fn lift(&mut self) -> bool {
        std::mem::replace(&mut self.on, false)
    }

    /// Whether the monitor of this connector is under it.
    pub fn covers(&self, connector: &str) -> bool {
        self.on && !is_built_in(connector)
    }
}

impl State {
    /// Reads the request again, after one of the folders changed.
    pub fn follow_dim(&mut self) {
        let asked = Wishes::folders(&self.wishes).and_then(dim::asked);
        if self.veil.follow(asked) {
            self.needs_redraw = true;
        }
    }

    /// Somebody is at the machine.
    pub fn lift_veil(&mut self) {
        if self.veil.lift() {
            self.needs_redraw = true;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use sysdeck_compositor::reexports::calloop::EventLoop;
    use sysdeck_compositor::reexports::wayland_server::Display;
    use sysdeck_monitors::Folders;

    use super::*;
    use crate::app::App;
    use crate::sync::ExplicitSync;

    fn compositor() -> State {
        let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
        let display: Display<State> = Display::new().unwrap();
        let sync = ExplicitSync::new(events.handle());
        State::new(
            &display.handle(),
            events.get_signal(),
            "unused".into(),
            sync,
            events.handle(),
        )
        .unwrap()
    }

    /// Folders of a test of its own, taken away at the end.
    struct Home(PathBuf);

    impl Home {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            Self(std::env::temp_dir().join(format!("sysdeck-veil-{}-{number}", std::process::id())))
        }

        fn folders(&self) -> Folders {
            Folders {
                config: self.0.join("config"),
                session: self.0.join("session"),
            }
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_file_puts_the_veil_on_and_a_key_lifts_it_and_each_asks_for_a_new_picture() {
        let home = Home::new();
        let mut state = compositor();
        state.wishes = Wishes::in_folders(home.folders());
        state.needs_redraw = false;

        dim::ask(&home.folders(), 1).unwrap();
        state.follow_dim();
        assert!(state.veil.covers("DP-1"));
        assert!(state.needs_redraw);

        state.needs_redraw = false;
        state.follow_dim();
        assert!(!state.needs_redraw, "the same request changes nothing");

        state.lift_veil();
        assert!(!state.veil.covers("DP-1"));
        assert!(state.needs_redraw);

        state.needs_redraw = false;
        state.lift_veil();
        assert!(
            !state.needs_redraw,
            "lifting what is not there changes nothing"
        );
    }

    #[test]
    fn taking_the_file_away_lifts_it_and_nested_there_is_no_file_to_follow() {
        let home = Home::new();
        let mut state = compositor();
        state.wishes = Wishes::in_folders(home.folders());
        dim::ask(&home.folders(), 1).unwrap();
        state.follow_dim();
        state.needs_redraw = false;

        dim::clear(&home.folders()).unwrap();
        state.follow_dim();
        assert!(!state.veil.covers("DP-1"));
        assert!(state.needs_redraw);

        let mut nested = compositor();
        nested.needs_redraw = false;
        nested.follow_dim();
        assert!(!nested.needs_redraw);
        assert!(!nested.veil.covers("DP-1"));
    }

    #[test]
    fn a_request_puts_it_on_once_and_taking_it_away_lifts_it() {
        let mut veil = Veil::default();
        assert!(!veil.follow(None));
        assert!(veil.follow(Some(1)));
        // The same file read again, as every change in the folder does.
        assert!(!veil.follow(Some(1)));
        assert!(veil.covers("DP-1"));
        assert!(veil.follow(None));
        assert!(!veil.covers("DP-1"));
    }

    #[test]
    fn what_was_lifted_by_a_key_does_not_come_back_with_the_same_request() {
        let mut veil = Veil::default();
        veil.follow(Some(1));
        assert!(veil.lift());
        assert!(!veil.lift());
        assert!(!veil.follow(Some(1)));
        assert!(!veil.covers("DP-1"));
        // A new request is another thing.
        assert!(veil.follow(Some(2)));
        assert!(veil.covers("DP-1"));
    }

    #[test]
    fn the_screen_built_in_is_never_under_it_but_every_other_is() {
        let mut veil = Veil::default();
        veil.follow(Some(1));
        for built_in in ["eDP-1", "LVDS-1", "DSI-1"] {
            assert!(!veil.covers(built_in), "{built_in}");
        }
        for outside in ["DP-1", "HDMI-A-1", "DP-2"] {
            assert!(veil.covers(outside), "{outside}");
        }
    }

    #[test]
    fn nothing_is_covered_while_it_is_off() {
        let veil = Veil::default();
        assert!(!veil.covers("DP-1"));
    }
}
