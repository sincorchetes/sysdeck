//! Whether the screen is being seen, which the compositor says in the folder of the session
//! (`sysdeck_monitors::capture`): the bar shows it for as long as it is so.

use std::error::Error;

use rust_i18n::t;

use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use sysdeck_monitors::{Folders, Watch, capture};

use crate::screen::Bar;

/// Tells the bar when a program starts or stops seeing the screen. Where the folder of the
/// session cannot be watched nothing is shown, and the bar says so once.
pub fn follow(events: &LoopHandle<'static, Bar>, bar: &mut Bar) -> Result<(), Box<dyn Error>> {
    // The compositor takes `WAYLAND_DISPLAY` away from the programs it starts, so the session is
    // named by `SYSDECK_WM_DISPLAY`: it is what `Folders::of_session` reads.
    let Some(folders) = Folders::of_session() else {
        return Ok(());
    };
    let watch = match Watch::of(&folders) {
        Ok(watch) => watch,
        Err(error) => {
            eprintln!("sysdeck-bar: it will not say that the screen is seen: {error}");
            return Ok(());
        }
    };
    bar.seen(capture::open(&folders) > 0, capture::paused(&folders));
    let source = Generic::new(watch, Interest::READ, Mode::Level);
    events.insert_source(source, move |_, watch, bar| {
        watch.taken();
        bar.seen(capture::open(&folders) > 0, capture::paused(&folders));
        Ok(PostAction::Continue)
    })?;
    Ok(())
}

/// What is being done to the screen, as the bar says it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Capture {
    #[default]
    Nothing,
    /// Seen by a program that shares or records it.
    Seen,
    /// A recording of it is paused.
    Paused,
}

impl Capture {
    /// A pause only counts while the screen is seen: one left in the folder is not told.
    pub fn of(seen: bool, paused: bool) -> Self {
        match (seen, paused) {
            (false, _) => Self::Nothing,
            (true, false) => Self::Seen,
            (true, true) => Self::Paused,
        }
    }

    /// What the bar says, if anything.
    pub fn words(self) -> Option<String> {
        match self {
            Self::Nothing => None,
            Self::Seen => Some(t!("bar.capturing").into_owned()),
            Self::Paused => Some(t!("bar.recording_paused").into_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_is_only_told_while_the_screen_is_seen() {
        assert_eq!(Capture::of(false, false), Capture::Nothing);
        assert_eq!(Capture::of(false, true), Capture::Nothing);
        assert_eq!(Capture::of(true, false), Capture::Seen);
        assert_eq!(Capture::of(true, true), Capture::Paused);
    }

    #[test]
    fn each_state_has_its_own_words_and_nothing_has_none() {
        assert_eq!(Capture::Nothing.words(), None);
        let (seen, paused) = (Capture::Seen.words(), Capture::Paused.words());
        assert!(seen.is_some() && paused.is_some());
        assert_ne!(seen, paused);
    }
}
