//! Domain model for running `app-sysdeck-*.service` transient units, custom/pinned favorites, and
//! discovered XDG `.desktop` applications.

use sysdeck_core::favorite_app::FavoriteApp;

pub const MAX_RUNNING_UNITS: usize = 64;
pub const MAX_DESKTOP_APPS: usize = 512;
pub const MAX_TEXT: usize = 120;
pub const UNIT_PREFIX: &str = "app-sysdeck-";

pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Converts an application name or ID into a safe systemd unit name component (`[a-z0-9-]+`, max 28
/// chars, never starting or ending with `-`).
pub fn unit_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = true;
    for ch in name.chars() {
        if slug.len() >= 28 {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() { "app".into() } else { slug }
}

pub fn valid_transient_unit_name(unit: &str) -> bool {
    unit.starts_with(UNIT_PREFIX)
        && unit.ends_with(".service")
        && unit.len() <= 80
        && unit
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningUnit {
    pub unit: String,
    pub description: String,
    pub active_state: String,
    pub sub_state: String,
}

impl RunningUnit {
    pub fn is_failed(&self) -> bool {
        self.active_state == "failed"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopApp {
    pub desktop_id: String,
    pub name: String,
    pub summary: String,
    pub program: String,
    pub args: Vec<String>,
    pub terminal: bool,
    pub categories: String,
}

impl DesktopApp {
    pub fn command_display(&self) -> String {
        let mut out = self.program.clone();
        for a in &self.args {
            out.push(' ');
            out.push_str(a);
        }
        clean(&out)
    }

    pub fn matches_filter(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let q = query.to_ascii_lowercase();
        self.name.to_ascii_lowercase().contains(&q)
            || self.summary.to_ascii_lowercase().contains(&q)
            || self.program.to_ascii_lowercase().contains(&q)
            || self.desktop_id.to_ascii_lowercase().contains(&q)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub running: Vec<RunningUnit>,
    pub custom_favorites: Vec<FavoriteApp>,
    pub pinned_ids: Vec<String>,
    /// The graphics card the user chose for each application.
    pub app_gpu: sysdeck_core::app_gpu::AppGpu,
    pub catalog: Vec<DesktopApp>,
}

impl Snapshot {
    pub fn is_pinned(&self, desktop_id: &str) -> bool {
        self.pinned_ids.iter().any(|d| d == desktop_id)
    }

    pub fn pinned_catalog_apps(&self) -> Vec<&DesktopApp> {
        self.catalog
            .iter()
            .filter(|a| self.is_pinned(&a.desktop_id))
            .collect()
    }
}

#[cfg(test)]
mod tests;
