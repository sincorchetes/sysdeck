//! The panel of the MIME types: every type grouped by category, the application that opens it
//! now, and the changes to the user's `mimeapps.list` (`docs/design/mime.md`). The files are
//! read and written straight, by `sysdeck-mimeapps`, on a task of their own; no process is
//! spawned.

use sysdeck_mimeapps::Dirs;
use sysdeck_panel::PanelView;

mod draw;
#[cfg(test)]
mod fixtures;
mod job;
mod keys;
mod load;
mod panel;
mod picker;
mod picker_draw;
mod text;
mod work;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "mime";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::MimePanel::new(Dirs::from_env()))
}

#[cfg(test)]
mod tests;
