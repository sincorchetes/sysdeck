//! The Terminal panel: the user's shell in a pseudo-terminal, inside the TUI.
//!
//! The program's output is read on its own thread and arrives as batched messages, so a
//! busy program never blocks the UI; memory is bounded by the size and scrollback limits
//! (see [`session`] and [`screen`]). Only [`system`] starts a process.

use sysdeck_panel::PanelView;

mod attach;
mod clicks;
mod draw;
mod keys;

mod layout;
mod link;
mod pane;
mod panel;
mod paste;
mod procfs;
mod pump;
mod replies;
pub use replies::{Colors, Replies};
mod report;
mod screen;
mod search;
mod selection;
mod session;
mod system;
mod tab_bar;
mod workspace;
mod writer;

/// The terminal underneath the panel, for the window that runs sysdeck.
pub mod host {
    pub use crate::{
        keys::encode as encode_key,
        paste::bytes as paste_bytes,
        report::{Mouse, report as mouse_report},
        screen::Screen,
        session::{Session, Size, Spawned, Spawner},
        system::SystemSpawner,
    };
}

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "terminal";

/// The panel, running the user's login shell, with the history the user chose (bounded here
/// too, whatever it is told).
pub fn panel_with(scrollback: usize) -> Box<dyn PanelView> {
    Box::new(panel::Terminal::new(
        Box::new(system::SystemSpawner::login_shell()),
        scrollback,
    ))
}

/// The panel with the history it has when nothing is chosen.
pub fn panel() -> Box<dyn PanelView> {
    panel_with(screen::SCROLLBACK_LINES)
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_has_a_single_glyph_icon() {
        let panel = panel();
        assert_eq!(panel.id(), ID);
        assert_eq!(panel.icon().chars().count(), 1);
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
