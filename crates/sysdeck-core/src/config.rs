//! What the user chose for sysdeck itself (the colors, the icons, which modules are on),
//! kept in `config.toml` of their own configuration folder.
//!
//! Part of the documented exception for files (see AGENTS.md): it reads and writes one small
//! file of the user's own, unprivileged, with no process spawned. What is in the file is
//! untrusted: it is bounded in size and every value is checked before it is used, and a file
//! that cannot be understood is an error told to the user, never a panic.

#[cfg(test)]
use std::{
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    app_gpu::AppGpu,
    backup_notices::BackupNotices,
    bar_indicators::BarIndicators,
    bar_tray::BarTray,
    clipboard_settings::ClipboardSettings,
    favorite_app::{self, FavoriteApp},
    notifications::NotificationSettings,
    printing_settings::PrintingSettings,
    session_power::SessionPower,
    terminal::TerminalSettings,
    user_profile::{self, UserProfile},
    wallpaper::WallpaperSettings,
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
    /// How long the notifications stay (see `notifications`).
    #[serde(skip_serializing_if = "NotificationSettings::is_unset")]
    pub notifications: NotificationSettings,
    /// What the system backups tell the user (see `backup_notices`).
    #[serde(skip_serializing_if = "BackupNotices::is_unset")]
    pub backup_notices: BackupNotices,
    /// How printing tells the user (see `printing_settings`).
    #[serde(skip_serializing_if = "PrintingSettings::is_unset")]
    pub printing: PrintingSettings,
    /// The desktop background (see `wallpaper`).
    #[serde(skip_serializing_if = "WallpaperSettings::is_unset")]
    pub wallpaper: WallpaperSettings,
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
        self.notifications = self.notifications.sanitized();
        self.printing = self.printing.sanitized();
        self.backup_notices = self.backup_notices.sanitized();
        self.wallpaper = self.wallpaper.sanitized();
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

/// What was found in the files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loaded {
    pub config: Config,
    /// Why the user's file could not be used, if it could not: the system-wide default (or the
    /// defaults) are used then.
    pub problem: Option<String>,
    /// Why the system-wide default could not be used, if it could not: it is ignored then.
    pub base_problem: Option<String>,
}

mod check;
mod file;
mod merge;
mod store;

pub use check::check_file;
pub use store::{SYSTEM_DEFAULT, Store};

#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod merge_tests;
#[cfg(test)]
mod merge_write_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod update_tests;
