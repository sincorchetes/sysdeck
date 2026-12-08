//! The Firewall panel: the state of the firewall services and the active rules, grouped
//! by network interface, one tab each.

use sysdeck_panel::PanelView;

rust_i18n::i18n!("locales", fallback = "en-US");

mod draw;
mod load;
mod panel;
mod rules_text;
pub mod rules_view;
mod status_text;
pub mod tasks;
pub mod ufw;
pub mod zones;

pub use load::{Load, RulesFailure};
pub use panel::{FirewallPanel, Message};

/// Id that routes messages to this panel.
pub const ID: &str = "firewall";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(FirewallPanel::new())
}
