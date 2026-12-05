//! How the filters are told to the user.

use rust_i18n::t;

use crate::model::{Level, Window};

/// How the filter is told to the user, for the header.
pub fn describe_level(level: Level) -> String {
    match level {
        Level::All => t!("level_all"),
        Level::Error => t!("level_error"),
        Level::Warning => t!("level_warning"),
        Level::Notice => t!("level_notice"),
        Level::Info => t!("level_info"),
    }
    .into_owned()
}

pub fn describe_window(window: Window) -> String {
    match window {
        Window::Hour => t!("window_hour"),
        Window::Day => t!("window_day"),
        Window::Week => t!("window_week"),
        Window::Forever => t!("window_forever"),
    }
    .into_owned()
}
