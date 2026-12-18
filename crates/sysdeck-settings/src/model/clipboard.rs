//! The rows of the clipboard history, and how each one changes the configuration.

use sysdeck_core::{clipboard_settings::ClipboardSettings, config::Config};

/// A line of the clipboard history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardRow {
    Enabled,
    Entries,
    Shown,
    Images,
    Pause,
    TextLimit,
    ImageLimit,
}

impl ClipboardRow {
    pub const ALL: [Self; 7] = [
        Self::Enabled,
        Self::Entries,
        Self::Shown,
        Self::Images,
        Self::Pause,
        Self::TextLimit,
        Self::ImageLimit,
    ];

    /// What choosing the row again does to `settings`.
    pub fn next(self, settings: &ClipboardSettings) -> ClipboardChange {
        match self {
            Self::Enabled => ClipboardChange::Enabled(!settings.enabled()),
            Self::Entries => ClipboardChange::Entries(settings.next_entries()),
            Self::Shown => ClipboardChange::Shown(settings.next_shown()),
            Self::Images => ClipboardChange::Images(!settings.images()),
            Self::Pause => ClipboardChange::Pause(!settings.paused()),
            Self::TextLimit => ClipboardChange::TextLimit(settings.next_text_limit_kib()),
            Self::ImageLimit => ClipboardChange::ImageLimit(settings.next_image_limit_mib()),
        }
    }
}

/// One change of the clipboard history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardChange {
    Enabled(bool),
    Entries(usize),
    Shown(usize),
    Images(bool),
    Pause(bool),
    TextLimit(usize),
    ImageLimit(usize),
}

impl ClipboardChange {
    pub fn apply(self, config: &mut Config) {
        let settings = &mut config.clipboard;
        match self {
            Self::Enabled(on) => settings.enabled = Some(on),
            Self::Entries(count) => settings.entries = Some(count),
            Self::Shown(count) => settings.shown = Some(count),
            Self::Images(on) => settings.images = Some(on),
            Self::Pause(on) => settings.pause = Some(on),
            Self::TextLimit(kib) => settings.text_limit_kib = Some(kib),
            Self::ImageLimit(mib) => settings.image_limit_mib = Some(mib),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_changes_its_own_setting_and_nothing_else() {
        for row in ClipboardRow::ALL {
            let mut config = Config::default();
            row.next(&config.clipboard).apply(&mut config);
            let mut expected = ClipboardSettings::default();
            match row {
                ClipboardRow::Enabled => expected.enabled = Some(false),
                ClipboardRow::Entries => expected.entries = Some(100),
                ClipboardRow::Shown => expected.shown = Some(15),
                ClipboardRow::Images => expected.images = Some(false),
                ClipboardRow::Pause => expected.pause = Some(true),
                ClipboardRow::TextLimit => expected.text_limit_kib = Some(4096),
                ClipboardRow::ImageLimit => expected.image_limit_mib = Some(32),
            }
            assert_eq!(config.clipboard, expected, "{row:?}");
        }
    }
}
