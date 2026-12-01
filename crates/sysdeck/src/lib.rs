rust_i18n::i18n!("locales", fallback = "en-US");

pub mod app;
pub mod clipboard;
#[cfg(test)]
mod fake;
mod help;
mod help_draw;
pub mod i18n;
pub mod prompt;
mod prompt_draw;
pub mod registry;
pub mod ui;
