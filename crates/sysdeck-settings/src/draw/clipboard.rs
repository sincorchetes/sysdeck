//! The words of the rows of the clipboard history.

use rust_i18n::t;
use sysdeck_core::clipboard_settings::ClipboardSettings;

use crate::model::ClipboardRow;

pub(super) fn label(row: ClipboardRow) -> String {
    match row {
        ClipboardRow::Enabled => t!("clipboard_enabled"),
        ClipboardRow::Entries => t!("clipboard_entries"),
        ClipboardRow::Shown => t!("clipboard_shown"),
        ClipboardRow::Images => t!("clipboard_images"),
        ClipboardRow::Pause => t!("clipboard_pause"),
        ClipboardRow::TextLimit => t!("clipboard_text_limit"),
        ClipboardRow::ImageLimit => t!("clipboard_image_limit"),
    }
    .into_owned()
}

pub(super) fn value(row: ClipboardRow, settings: &ClipboardSettings) -> String {
    match row {
        ClipboardRow::Enabled => on_off(settings.enabled()),
        ClipboardRow::Entries => settings.entries().to_string(),
        ClipboardRow::Shown => settings.shown().to_string(),
        ClipboardRow::Images => on_off(settings.images()),
        ClipboardRow::Pause => on_off(settings.paused()),
        ClipboardRow::TextLimit => t!("size_kib", count = settings.text_limit_kib()).into_owned(),
        ClipboardRow::ImageLimit => t!("size_mib", count = settings.image_limit_mib()).into_owned(),
    }
}

fn on_off(on: bool) -> String {
    if on { t!("state_on") } else { t!("state_off") }.into_owned()
}
