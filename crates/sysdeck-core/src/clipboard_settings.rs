//! What the user chose for the clipboard history: whether it runs, how much it keeps and how much
//! the menu lists. Kept in `config.toml` (`[clipboard]`), so it is untrusted: a number outside
//! its bounds is dropped. See `docs/design/clipboard.md`.

use serde::{Deserialize, Serialize};

/// What the settings go through, in the order the Settings panel offers them.
const ENTRIES: [usize; 5] = [10, 25, 50, 100, 200];
const SHOWN: [usize; 4] = [10, 15, 20, 30];
const TEXT_KIB: [usize; 4] = [64, 256, 1024, 4096];
const IMAGE_MIB: [usize; 4] = [4, 16, 32, 64];

pub const DEFAULT_ENTRIES: usize = 50;
pub const DEFAULT_SHOWN: usize = 10;
pub const DEFAULT_TEXT_KIB: usize = 1024;
pub const DEFAULT_IMAGE_MIB: usize = 16;
/// The bounds are the ends of the steps: no one can ask for more than the service is built for.
pub const MOST_ENTRIES: usize = 200;
pub const LEAST_ENTRIES: usize = 10;
pub const MOST_SHOWN: usize = 30;
pub const LEAST_SHOWN: usize = 10;
pub const MOST_TEXT_KIB: usize = 4096;
pub const MOST_IMAGE_MIB: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardSettings {
    /// Whether the history runs at all. Nothing chosen means yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// How many entries are kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<usize>,
    /// How many entries the menu lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<usize>,
    /// Whether images are kept. Nothing chosen means yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<bool>,
    /// Whether nothing is kept for now. Nothing chosen means it is kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause: Option<bool>,
    /// The most a text may weigh, in KiB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_limit_kib: Option<usize>,
    /// The most an image may weigh, in MiB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_limit_mib: Option<usize>,
}

/// The step after `now` in `steps`, going round to the first.
fn after(now: usize, steps: &[usize]) -> usize {
    steps
        .iter()
        .copied()
        .find(|step| *step > now)
        .or_else(|| steps.first().copied())
        .unwrap_or(now)
}

/// `chosen` if it is in `least..=most`, else nothing.
fn within(chosen: Option<usize>, least: usize, most: usize) -> Option<usize> {
    chosen.filter(|number| (least..=most).contains(number))
}

impl ClipboardSettings {
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    /// The same choices with what is not sensible dropped.
    pub fn sanitized(mut self) -> Self {
        self.entries = within(self.entries, LEAST_ENTRIES, MOST_ENTRIES);
        self.shown = within(self.shown, LEAST_SHOWN, MOST_SHOWN);
        self.text_limit_kib = within(self.text_limit_kib, 1, MOST_TEXT_KIB);
        self.image_limit_mib = within(self.image_limit_mib, 1, MOST_IMAGE_MIB);
        self
    }

    pub fn enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }

    /// How many entries are kept: never fewer than the menu lists.
    pub fn entries(&self) -> usize {
        self.entries.unwrap_or(DEFAULT_ENTRIES).max(self.shown())
    }

    pub fn shown(&self) -> usize {
        self.shown.unwrap_or(DEFAULT_SHOWN)
    }

    pub fn images(&self) -> bool {
        self.images.unwrap_or(true)
    }

    pub fn paused(&self) -> bool {
        self.pause.unwrap_or(false)
    }

    pub fn text_limit_kib(&self) -> usize {
        self.text_limit_kib.unwrap_or(DEFAULT_TEXT_KIB)
    }

    pub fn image_limit_mib(&self) -> usize {
        self.image_limit_mib.unwrap_or(DEFAULT_IMAGE_MIB)
    }

    /// The value the Settings panel sets when the row is chosen again.
    pub fn next_entries(&self) -> usize {
        after(self.entries(), &ENTRIES)
    }

    pub fn next_shown(&self) -> usize {
        after(self.shown(), &SHOWN)
    }

    pub fn next_text_limit_kib(&self) -> usize {
        after(self.text_limit_kib(), &TEXT_KIB)
    }

    pub fn next_image_limit_mib(&self) -> usize {
        after(self.image_limit_mib(), &IMAGE_MIB)
    }
}

#[cfg(test)]
mod tests;
