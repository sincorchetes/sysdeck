//! What the user chose for printing (`[printing]` in `config.toml`, see
//! `sysdeck_core::printing_settings`), read when the service starts and when it is told to
//! `Reload`. The file is the user's own and is read, never written.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use sysdeck_core::{config::Store, printing_settings::PrintingSettings};

/// Where the choices come from.
pub trait Settings: Send + Sync {
    fn current(&self) -> PrintingSettings;
}

/// The `config.toml` of the user; the defaults if it cannot be read.
pub struct OfUser;

impl Settings for OfUser {
    fn current(&self) -> PrintingSettings {
        from_store(Store::of_user())
    }
}

/// What `store` holds of printing; the defaults if there is no store or it cannot be read.
pub fn from_store(store: Option<Store>) -> PrintingSettings {
    store.map_or_else(PrintingSettings::default, |store| {
        store.load().config.printing
    })
}

/// Nothing chosen: what a service gets until it is told where to read.
pub struct Defaults;

impl Settings for Defaults {
    fn current(&self) -> PrintingSettings {
        PrintingSettings::default()
    }
}

/// Whether a notice may say the name of a document: one flag for the call that changes it and the
/// loop that tells, which never sees a half-changed choice.
#[derive(Clone, Default)]
pub struct Titles(Arc<AtomicBool>);

impl Titles {
    pub fn shown(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn set(&self, shown: bool) {
        self.0.store(shown, Ordering::Relaxed);
    }
}

/// The choices and where they are read again from.
#[derive(Clone)]
pub struct Choices {
    source: Arc<dyn Settings>,
    titles: Titles,
}

impl Choices {
    /// Reads the source once, so a service starts with what the user chose.
    pub fn new(source: Arc<dyn Settings>) -> Self {
        let choices = Self {
            source,
            titles: Titles::default(),
        };
        choices.reload();
        choices
    }

    pub fn titles(&self) -> Titles {
        self.titles.clone()
    }

    /// Reads the source again (the user changed it).
    pub fn reload(&self) {
        self.titles.set(self.source.current().show_titles());
    }
}

#[cfg(test)]
mod tests;
