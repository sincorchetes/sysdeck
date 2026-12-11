//! `sysdeck-wm`, told through files and not a socket (`sysdeck-monitors`): it writes the
//! monitors it sees, and applies what is written for it. A change on trial is written apart,
//! and the compositor forgets it by itself if nobody keeps it.

use std::{ffi::OsString, fs, io, path::Path};

use rust_i18n::t;
use sysdeck_monitors::{Entry, Folders, Wish, is_built_in, read, with, write};

use super::model::{Compositor, Kind, Mode, Screen, Settings, Transform};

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
            mode: settings.mode.map(|mode| sysdeck_monitors::Mode {
                width: mode.width,
                height: mode.height,
                refresh: mode.refresh,
            }),
            side: settings.side,
            // A conversion from a float saturates; the file takes only what is offered.
            scale: settings.scale.map(|scale| (scale * 100.0).round() as u16),
        };
        read(path)
            .and_then(|entries| write(path, &with(entries, Entry::wanted(name, wish))))
            .map_err(|e| e.to_string())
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

fn screen(entry: Entry) -> Screen {
    let label = if is_built_in(&entry.name) {
        t!("built_in")
    } else {
        t!("external")
    };
    Screen {
        kind: Kind::SysdeckWm,
        label: label.into_owned(),
        modes: entry.modes.into_iter().map(mode).collect(),
        current: entry.now.map(mode),
        current_scale: entry.now_scale.map(factor),
        now: Settings {
            on: entry.wish.on,
            mode: entry.wish.mode.map(mode),
            scale: entry.wish.scale.map(factor),
            transform: Transform::Normal,
            position: None,
            side: entry.wish.side,
        },
        name: entry.name,
    }
}

impl Compositor for SysdeckWm {
    fn screens(&self) -> Result<Vec<Screen>, String> {
        let seen = read(&self.folders.seen()).map_err(|e| e.to_string())?;
        Ok(seen.into_iter().map(screen).collect())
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
