rust_i18n::i18n!("locales", fallback = "en-US");

pub mod app;
pub mod clipboard;
pub mod clock;
#[cfg(test)]
mod fake;
mod help;
mod help_draw;
mod hints;
mod hints_draw;
pub mod i18n;
mod icons;
mod nix_draw;
mod nix_modal;
pub mod prompt;
mod prompt_draw;
pub mod registry;
pub mod startup;
pub mod ui;
