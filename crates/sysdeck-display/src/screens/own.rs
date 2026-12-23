//! `sysdeck-wm`, told through files and not a socket (`sysdeck-monitors`): it writes the
//! monitors it sees, and applies what is written for it. A change on trial is written apart,
//! and the compositor forgets it by itself if nobody keeps it.

use std::{ffi::OsString, fs, io, path::Path};

use rust_i18n::t;
use sysdeck_monitors::hdr::{self, Monitor as HdrMonitor, Report};
use sysdeck_monitors::{Entry, Folders, Wish, is_built_in, read, update, with};

use super::model::{Compositor, Mode, Screen, Settings};

pub struct SysdeckWm {
    folders: Folders,
}

impl SysdeckWm {
    pub fn at(folders: Folders) -> Self {
        Self { folders }
    }

    /// The running `sysdeck-wm`, if this session is one: it has said what it sees.
    pub fn of_session() -> Option<Self> {
        let display: OsString = std::env::var_os("WAYLAND_DISPLAY")?;
        let folders = Folders::of_user(&display)?;
        folders.seen().is_file().then(|| Self::at(folders))
    }

    /// Writes what is wanted of one monitor into a file, keeping the others.
    fn put(path: &Path, name: &str, settings: &Settings) -> Result<(), String> {
        let wish = Wish {
            on: settings.on,
            size: settings.size,
            rate: settings.rate,
            side: settings.side,
            rotation: settings.rotation,
            // A conversion from a float saturates; the file takes only what is offered.
            scale: settings.scale.map(|scale| (scale * 100.0).round() as u16),
        };
        // One turn with `sysdeck-wm`, which changes the same file with its keys.
        update(path, |entries| with(entries, Entry::wanted(name, wish))).map_err(|e| e.to_string())
    }
}

fn mode(mode: sysdeck_monitors::Mode) -> Mode {
    Mode {
        width: mode.width,
        height: mode.height,
        refresh: mode.refresh,
    }
}

/// A percentage as the panel counts scales.
pub fn factor(percent: u16) -> f64 {
    f64::from(percent) / 100.0
}

fn screen(entry: Entry, hdr: &[HdrMonitor]) -> Screen {
    let hdr = hdr
        .iter()
        .find(|monitor| monitor.name == entry.name)
        .map(|monitor| monitor.status);
    let label = if is_built_in(&entry.name) {
        t!("built_in")
    } else {
        t!("external")
    };
    Screen {
        label: label.into_owned(),
        modes: entry.modes.into_iter().map(mode).collect(),
        current: entry.now.map(mode),
        current_scale: entry.now_scale.map(factor),
        now: Settings {
            on: entry.wish.on,
            size: entry.wish.size,
            rate: entry.wish.rate,
            scale: entry.wish.scale.map(factor),
            side: entry.wish.side,
            rotation: entry.wish.rotation,
        },
        hdr,
        name: entry.name,
    }
}

/// What the compositor said of HDR, if it was asked for; nothing otherwise.
fn hdr_monitors(folders: &Folders) -> Vec<HdrMonitor> {
    match hdr::read(folders) {
        Report::Monitors(monitors) => monitors,
        Report::NotAsked | Report::Unreadable => Vec::new(),
    }
}

impl Compositor for SysdeckWm {
    fn screens(&self) -> Result<Vec<Screen>, String> {
        let seen = read(&self.folders.seen()).map_err(|e| e.to_string())?;
        let hdr = hdr_monitors(&self.folders);
        Ok(seen.into_iter().map(|entry| screen(entry, &hdr)).collect())
    }

    fn apply(&self, name: &str, settings: &Settings) -> Result<(), String> {
        Self::put(&self.folders.trial(), name, settings)
    }

    /// Saved first, so that forgetting the trial changes nothing on the screen.
    fn keep(&self, name: &str, settings: &Settings) -> Result<(), String> {
        Self::put(&self.folders.saved(), name, settings)?;
        match fs::remove_file(self.folders.trial()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
