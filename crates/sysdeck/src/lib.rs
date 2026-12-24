rust_i18n::i18n!("locales", fallback = "en-US");

pub mod app;
mod calendar;
mod calendar_draw;
pub mod check_config;
pub mod cli;
pub mod clipboard;
pub mod clock;
pub mod desktop_keys;
#[cfg(test)]
mod fake;
mod help;
mod help_draw;
mod hits;
pub mod i18n;
mod icons;
pub mod nested;
mod nix_draw;
mod nix_modal;
#[cfg(all(feature = "apps", feature = "mime"))]
pub mod open;
pub mod osd;
pub use sysdeck_auth::prompt;
mod prompt_draw;
pub mod radio;
pub mod registry;
pub mod startup;
pub mod ui;
