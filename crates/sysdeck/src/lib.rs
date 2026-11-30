rust_i18n::i18n!("locales", fallback = "en-US");

pub mod app;
#[cfg(test)]
mod fake;
pub mod i18n;
pub mod prompt;
mod prompt_draw;
pub mod registry;
pub mod ui;
