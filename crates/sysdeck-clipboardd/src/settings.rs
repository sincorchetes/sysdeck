//! What the user chose for the history (`[clipboard]` in `config.toml`, see
//! `sysdeck_core::clipboard_settings`), read when the service starts and when it is told to
//! `Reload`. The file is the user's own and is read, never written.

use sysdeck_core::{clipboard_settings::ClipboardSettings, config::Store};

use crate::history::Limits;

/// Where the choices come from.
pub trait Settings: Send + Sync {
    fn current(&self) -> ClipboardSettings;
}

/// The `config.toml` of the user; the defaults if it cannot be read.
pub struct OfUser;

impl Settings for OfUser {
    fn current(&self) -> ClipboardSettings {
        from_store(Store::of_user())
    }
}

/// What `store` holds of the history; the defaults if there is no store or it cannot be read.
pub fn from_store(store: Option<Store>) -> ClipboardSettings {
    store.map_or_else(ClipboardSettings::default, |store| {
        store.load().config.clipboard
    })
}

/// Nothing chosen: what a service gets until it is told where to read.
pub struct Defaults;

impl Settings for Defaults {
    fn current(&self) -> ClipboardSettings {
        ClipboardSettings::default()
    }
}

/// The limits the choices stand for.
pub fn limits_of(settings: &ClipboardSettings) -> Limits {
    Limits {
        entries: settings.entries(),
        text_bytes: settings.text_limit_kib() * 1024,
        image_bytes: settings.image_limit_mib() * 1024 * 1024,
        images: settings.images(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_chosen_is_the_default_limits() {
        assert_eq!(limits_of(&ClipboardSettings::default()), Limits::default());
    }

    #[test]
    fn each_choice_reaches_its_limit() {
        let chosen = ClipboardSettings {
            entries: Some(100),
            shown: Some(10),
            images: Some(false),
            text_limit_kib: Some(64),
            image_limit_mib: Some(4),
            ..ClipboardSettings::default()
        };
        assert_eq!(
            limits_of(&chosen),
            Limits {
                entries: 100,
                text_bytes: 64 * 1024,
                image_bytes: 4 * 1024 * 1024,
                images: false,
            }
        );
    }

    #[test]
    fn the_history_never_keeps_fewer_than_the_menu_lists() {
        let chosen = ClipboardSettings {
            entries: Some(10),
            shown: Some(30),
            ..ClipboardSettings::default()
        };
        assert_eq!(limits_of(&chosen).entries, 30);
    }
}

#[cfg(test)]
mod store_tests {
    use super::*;

    #[test]
    fn what_the_file_says_is_read_and_a_missing_one_is_the_default() {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-clip-settings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("config.toml");
        std::fs::write(&path, "[clipboard]\nshown = 15\nenabled = false\n").unwrap();
        let read = from_store(Some(Store::at(path)));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((read.shown(), read.enabled()), (15, false));
        assert_eq!(from_store(None), ClipboardSettings::default());
    }
}
