//! The API every panel of the sysdeck TUI is written against.
//!
//! A panel is its own crate that implements [`PanelView`]; the `sysdeck` binary
//! lists the panels it was built with and drives them through this trait. This
//! crate holds no D-Bus code and no panel logic.

rust_i18n::i18n!("locales", fallback = "en-US");

mod job;
pub mod palette;
mod panel;
mod placeholder;
mod scroll;

pub use job::{Job, Message, Outbox, Update};
pub use panel::{Focus, PanelView};
pub use placeholder::Placeholder;
pub use scroll::{PAGE, Scroll};
