//! The Finder panel: find files by name in the home of the user, over the index that
//! `sysdeck-finder-scan` makes (`docs/design/finder.md`).
//!
//! The panel only reads that index, and only looks at files to see that a path is still there before it
//! is offered. It changes nothing: copying a path is all it does with one. The index is held and
//! searched by a job (`job`), so that what takes time never runs on the thread that draws.

mod age;
mod draw;
mod job;
mod keys;
mod model;
mod panel;
mod state;
#[cfg(test)]
mod testing;

pub use job::{Message, Request, Scanner};
pub use model::{IndexState, Row, Summary, Then, Verdict};

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "finder";

pub fn panel() -> Box<dyn sysdeck_panel::PanelView> {
    Box::new(panel::FinderPanel::new())
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        let panel = panel();
        assert_eq!(panel.id(), ID);
        assert_eq!(rust_i18n::t!("title", locale = "en-US"), "Finder");
        assert_eq!(rust_i18n::t!("title", locale = "es-ES"), "Buscador");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
