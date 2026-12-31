//! The panel of the printers and the print queue of the user: the queue (and cancel, hold and
//! release on the user's own jobs) comes from `sysdeck-printingd`, and the printers, their
//! administration and the test page from cupsd over IPP on its unix socket (`sysdeck-ipp`,
//! `docs/design/printing.md`). The panel is unprivileged and sends nothing that needs an
//! administrator. Reading goes on only while the panel is on screen.

use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use sysdeck_panel::PanelView;

mod add;
mod backend;
mod change;
mod connection;
mod discovery;
mod draw;
#[cfg(test)]
mod fake_cupsd;
#[cfg(test)]
mod fixtures;
mod helper;
#[cfg(test)]
mod ipp_tests;
mod job;
#[cfg(test)]
mod not_installed_tests;
mod notice;
mod panel;
mod presence;
mod queue;
mod testpage;
mod text;
mod work;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "printing";

pub fn panel() -> Box<dyn PanelView> {
    let panel = panel::PrintingPanel::new(
        Arc::new(backend::Ipp::local().with_queue(Arc::new(queue::AtTheDoor::new()))),
        epoch_seconds,
    );
    Box::new(panel.with_discovery(Arc::new(discovery::Local::system())))
}

fn epoch_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use rust_i18n::t;
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        let panel = panel();
        assert_eq!(panel.id(), ID);
        assert_eq!(panel.icon(), "\u{f02f}");
        assert_eq!(t!("title", locale = "en-US"), "Printing");
        assert!(!t!("title", locale = "es-ES").contains("title"));
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }

    #[test]
    fn the_clock_gives_a_time_after_2020() {
        assert!(epoch_seconds() > 1_577_836_800);
    }
}
