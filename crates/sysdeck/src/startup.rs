//! What the shell takes from the configuration file when it starts: the colors, the icons,
//! which modules are on and whether the module list is folded.

use sysdeck_core::config::{Config, Store};
use sysdeck_panel::{
    look,
    palette::{self, Profile},
};

pub struct Startup {
    pub config: Config,
    /// Why the file could not be used, if it could not.
    pub problem: Option<String>,
    /// Where the file is, if the user has a home to keep it in.
    pub store: Option<Store>,
}

impl Startup {
    /// Reads the file of the user.
    pub fn load() -> Self {
        let Some(store) = Store::of_user() else {
            return Self::without_file();
        };
        let loaded = store.load();
        Self {
            config: loaded.config,
            problem: loaded.problem,
            store: Some(store),
        }
    }

    pub fn without_file() -> Self {
        Self {
            config: Config::default(),
            problem: None,
            store: None,
        }
    }

    /// Makes the colors and the icons what the file says (or, where it says nothing, what
    /// suits the terminal).
    pub fn apply(&self, console: bool) {
        palette::use_profile(profile_for(&self.config, console));
        look::use_ascii_icons(ascii_icons_for(&self.config, console));
    }
}

/// Whether this is the console of Linux, which has 16 colors and a font with no icons.
pub fn on_console() -> bool {
    std::env::var("TERM").is_ok_and(|term| term == "linux")
}

/// The profile chosen, or the one that suits the terminal.
pub fn profile_for(config: &Config, console: bool) -> Profile {
    config
        .profile
        .as_deref()
        .and_then(Profile::from_key)
        .unwrap_or(if console {
            Profile::Basic16
        } else {
            Profile::default()
        })
}

pub fn ascii_icons_for(config: &Config, console: bool) -> bool {
    config.ascii_icons.unwrap_or(console)
}

#[cfg(test)]
mod tests;
