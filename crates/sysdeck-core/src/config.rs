//! What the user chose for sysdeck itself (the colors, the icons, which modules are on),
//! kept in `config.toml` of their own configuration folder.
//!
//! Part of the documented exception for files (see AGENTS.md): it reads and writes one small
//! file of the user's own, unprivileged, with no process spawned. What is in the file is
//! untrusted: it is bounded in size and every value is checked before it is used, and a file
//! that cannot be understood is an error told to the user, never a panic.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    app_gpu::AppGpu,
    bar_indicators::BarIndicators,
    bar_tray::BarTray,
    clipboard_settings::ClipboardSettings,
    favorite_app::{self, FavoriteApp},
    session_power::SessionPower,
    terminal::TerminalSettings,
    user_profile::{self, UserProfile},
};

/// The most bytes of the file that are read: a configuration is a few lines.
pub const MAX_BYTES: u64 = 16 * 1024;
/// The most modules that can be turned off, and the longest id of one.
const MAX_DISABLED: usize = 64;
const MAX_ID: usize = 32;
/// The module that turns the others on and off: it cannot be turned off itself.
pub const SETTINGS_ID: &str = "settings";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The color profile, by key. Nothing chosen means the one that suits the terminal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Whether the icons are plain letters. Nothing chosen means whatever suits the terminal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ascii_icons: Option<bool>,
    /// Whether the module list is folded to its icons.
    pub folded: bool,
    /// The ids of the modules that are turned off.
    pub disabled: Vec<String>,
    /// Whether the power profile follows the supply on a laptop (full performance on the
    /// mains, balanced on the battery). Nothing chosen means yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_power: Option<bool>,
    /// The power profiles the user made (see `user_profile`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub power_profiles: Vec<UserProfile>,
    /// Desktop entry IDs (`foo.desktop`) pinned as favorites in the Apps panel.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pinned_apps: Vec<String>,
    /// User-defined favorite applications launched via `StartTransientUnit` or Terminal.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub favorite_apps: Vec<FavoriteApp>,
    /// The graphics card the user chose for an application (see `app_gpu`).
    #[serde(skip_serializing_if = "AppGpu::is_unset")]
    pub app_gpu: AppGpu,
    /// What to do with the lid, when idle and on a low battery (see `session_power`).
    #[serde(skip_serializing_if = "SessionPower::is_unset")]
    pub session_power: SessionPower,
    /// How the tray of the bar looks (see `bar_tray`).
    #[serde(skip_serializing_if = "BarTray::is_unset")]
    pub bar_tray: BarTray,
    /// Which indicators the bar shows and where (see `bar_indicators`).
    #[serde(skip_serializing_if = "BarIndicators::is_unset")]
    pub bar_indicators: BarIndicators,
    /// How the Terminal panel behaves (see `terminal`).
    #[serde(skip_serializing_if = "TerminalSettings::is_unset")]
    pub terminal: TerminalSettings,
    /// How the clipboard history behaves (see `clipboard_settings`).
    #[serde(skip_serializing_if = "ClipboardSettings::is_unset")]
    pub clipboard: ClipboardSettings,
}

impl Config {
    /// Whether automatic power management is on: it is, unless the user turned it off.
    pub fn auto_power_on(&self) -> bool {
        self.auto_power.unwrap_or(true)
    }

    /// The same configuration with every value checked: what cannot be right is dropped.
    fn sanitized(mut self) -> Self {
        self.profile = self.profile.filter(|key| is_id(key));
        self.disabled.retain(|id| is_id(id) && id != SETTINGS_ID);
        self.disabled.sort();
        self.disabled.dedup();
        self.disabled.truncate(MAX_DISABLED);
        self.power_profiles = user_profile::sanitized(self.power_profiles);
        self.pinned_apps = favorite_app::sanitized_pinned(self.pinned_apps);
        self.favorite_apps = favorite_app::sanitized_favorites(self.favorite_apps);
        self.app_gpu = self.app_gpu.sanitized();
        self.session_power = self.session_power.sanitized();
        self.bar_tray = self.bar_tray.sanitized();
        self.bar_indicators = self.bar_indicators.sanitized();
        self.terminal = self.terminal.sanitized();
        self.clipboard = self.clipboard.sanitized();
        self
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        !self.disabled.iter().any(|d| d == id)
    }

    /// Saves a power profile of the user's, replacing the one called `replacing` when there is
    /// one, or says why it cannot be saved.
    pub fn save_power_profile(
        &mut self,
        replacing: Option<&str>,
        profile: UserProfile,
    ) -> Result<(), user_profile::SaveError> {
        user_profile::can_save(&self.power_profiles, replacing, &profile)?;
        match replacing.and_then(|n| self.power_profiles.iter().position(|p| p.name == n)) {
            Some(at) => self.power_profiles[at] = profile,
            None => self.power_profiles.push(profile),
        }
        Ok(())
    }

    /// Forgets the power profile called `name`.
    pub fn delete_power_profile(&mut self, name: &str) {
        self.power_profiles.retain(|p| p.name != name);
    }

    pub fn toggle_pinned_app(&mut self, desktop_id: &str) -> bool {
        if let Some(pos) = self.pinned_apps.iter().position(|d| d == desktop_id) {
            self.pinned_apps.remove(pos);
            false
        } else if favorite_app::valid_desktop_id(desktop_id) {
            self.pinned_apps.push(desktop_id.to_owned());
            self.pinned_apps =
                favorite_app::sanitized_pinned(std::mem::take(&mut self.pinned_apps));
            true
        } else {
            false
        }
    }

    pub fn save_favorite_app(
        &mut self,
        replacing: Option<&str>,
        app: FavoriteApp,
    ) -> Result<(), favorite_app::SaveAppError> {
        favorite_app::can_save(&self.favorite_apps, replacing, &app)?;
        match replacing.and_then(|n| self.favorite_apps.iter().position(|a| a.name == n)) {
            Some(at) => self.favorite_apps[at] = app,
            None => self.favorite_apps.push(app),
        }
        Ok(())
    }

    pub fn delete_favorite_app(&mut self, name: &str) {
        self.favorite_apps.retain(|a| a.name != name);
    }

    /// Turns a module on or off. The settings module stays on.
    pub fn set_enabled(&mut self, id: &str, on: bool) {
        self.disabled.retain(|d| d != id);
        if !on && id != SETTINGS_ID && is_id(id) {
            self.disabled.push(id.to_owned());
            self.disabled.sort();
            self.disabled.truncate(MAX_DISABLED);
        }
    }
}

/// An id of a module or a profile: lowercase letters, digits and `-`, short.
fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_ID
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// What was found in the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loaded {
    pub config: Config,
    /// Why the file could not be used, if it could not: the defaults are used then.
    pub problem: Option<String>,
}

/// The configuration file.
#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// `config.toml` in `$XDG_CONFIG_HOME/sysdeck` or `~/.config/sysdeck`, if there is a
    /// home to put it in.
    pub fn of_user() -> Option<Self> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                let home = PathBuf::from(std::env::var_os("HOME")?);
                home.is_absolute().then(|| home.join(".config"))
            })?;
        Some(Self::at(base.join("sysdeck").join("config.toml")))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the file. One that is not there is the defaults, with nothing wrong.
    pub fn load(&self) -> Loaded {
        match read(&self.path) {
            Ok(None) => Loaded::default(),
            Ok(Some(config)) => Loaded {
                config: config.sanitized(),
                problem: None,
            },
            Err(problem) => Loaded {
                config: Config::default(),
                problem: Some(problem),
            },
        }
    }

    /// Applies `change` to what is in the file now and writes it back, so two writers do
    /// not undo each other. A file that cannot be understood is kept as `config.toml.broken`
    /// before it is replaced.
    pub fn update(&self, change: impl FnOnce(&mut Config)) -> io::Result<()> {
        let loaded = self.load();
        let target = fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        if loaded.problem.is_some() {
            let _ = fs::rename(&target, target.with_extension("toml.broken"));
        }
        let mut config = loaded.config;
        change(&mut config);
        let text = toml::to_string(&config.sanitized()).map_err(io::Error::other)?;
        write(&target, &text)
    }
}

/// The file as a configuration; `None` if there is no file.
fn read(path: &Path) -> Result<Option<Config>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("it is not a regular file".to_owned());
    }
    let mut text = String::new();
    file.take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("it is longer than {MAX_BYTES} bytes"));
    }
    toml::from_str(&text)
        .map(Some)
        .map_err(|e| e.message().to_owned())
}

/// Writes `text` to `target` through a file of its own that is then renamed over it, so a
/// crash never leaves half a file. Only the user can read it.
fn write(target: &Path, text: &str) -> io::Result<()> {
    let folder = target
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let temporary = folder.join(format!(".config.toml.{}", std::process::id()));
    let result = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&temporary, target));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests;
