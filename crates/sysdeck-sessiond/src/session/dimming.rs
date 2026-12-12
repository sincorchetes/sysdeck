//! Dims the screen before it locks, and gives its light back to whoever comes back.
//!
//! The backlight of a screen built into the machine is lowered: it is read from
//! `/sys/class/backlight` and set through logind (`SetBrightness` of the session), which is how a
//! program with no privileges does it; nothing is written to `/sys`, and what comes from there is
//! bounded before it is used. A monitor on a cable has no backlight, so the compositor is asked
//! to draw darker over it, with a file (`sysdeck_monitors::dim`).

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use sysdeck_monitors::{Folders, dim};
use zbus::{Connection, Proxy};

const BACKLIGHTS: &str = "/sys/class/backlight";
const LOGIN: &str = "org.freedesktop.login1";
const SESSION_PATH: &str = "/org/freedesktop/login1/session/auto";
const SESSION: &str = "org.freedesktop.login1.Session";
/// The share of its light the screen keeps while dimmed, in percent.
const KEPT_PERCENT: u32 = 30;
/// The longest a name or a number read from `/sys` is believed to be.
const LONGEST: u64 = 64;

/// The light before it was dimmed, and what it was dimmed to.
struct Dimmed {
    name: String,
    before: u32,
    to: u32,
}

pub struct Dimmer {
    folder: PathBuf,
    dimmed: Option<Dimmed>,
    /// Where the compositor of the session is asked to draw darker, if there is one.
    compositor: Option<Folders>,
    asked_of_compositor: bool,
}

impl Default for Dimmer {
    fn default() -> Self {
        let display = std::env::var_os("WAYLAND_DISPLAY");
        Self::at(BACKLIGHTS).asking(display.and_then(|display| Folders::of_user(&display)))
    }
}

impl Dimmer {
    pub fn at(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            dimmed: None,
            compositor: None,
            asked_of_compositor: false,
        }
    }

    /// Asks the compositor that keeps its files in these folders to dim what has no backlight.
    pub fn asking(self, compositor: Option<Folders>) -> Self {
        Self { compositor, ..self }
    }

    pub fn is_dimmed(&self) -> bool {
        self.dimmed.is_some() || self.asked_of_compositor
    }

    /// Dims, once: dimmed again while dimmed is not dimmed twice, which would lose the light to
    /// give back. A machine with no backlight is left to the compositor.
    pub(super) async fn dim(&mut self, system: &Connection) -> zbus::Result<()> {
        if self.is_dimmed() {
            return Ok(());
        }
        if let Some(compositor) = &self.compositor {
            match dim::ask(compositor, request()) {
                Ok(()) => self.asked_of_compositor = true,
                Err(error) => {
                    eprintln!("sysdeck-sessiond: the compositor was not asked to dim: {error}")
                }
            }
        }
        self.lower(system).await
    }

    async fn lower(&mut self, system: &Connection) -> zbus::Result<()> {
        let Some((name, before)) = finest(&self.folder) else {
            return Ok(());
        };
        let to = (before.saturating_mul(KEPT_PERCENT) / 100).max(1);
        if to >= before {
            return Ok(());
        }
        set(system, &name, to).await?;
        self.dimmed = Some(Dimmed { name, before, to });
        Ok(())
    }

    /// Gives the light back, unless somebody set another one meanwhile: that is theirs.
    pub(super) async fn restore(&mut self, system: &Connection) -> zbus::Result<()> {
        if let Some(compositor) = &self.compositor
            && std::mem::take(&mut self.asked_of_compositor)
            && let Err(error) = dim::clear(compositor)
        {
            eprintln!("sysdeck-sessiond: the request to dim was not taken away: {error}");
        }
        let Some(dimmed) = self.dimmed.take() else {
            return Ok(());
        };
        if number(&self.folder.join(&dimmed.name).join("brightness")) != Some(dimmed.to) {
            return Ok(());
        }
        set(system, &dimmed.name, dimmed.before).await
    }
}

/// A number nobody used before: the time, to the nanosecond.
fn request() -> u64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
}

async fn set(system: &Connection, name: &str, value: u32) -> zbus::Result<()> {
    let session = Proxy::new(system, LOGIN, SESSION_PATH, SESSION).await?;
    session
        .call_method("SetBrightness", &("backlight", name, value))
        .await?;
    Ok(())
}

/// The backlight with the most steps, which is the one that can be set the finest: its name and
/// how bright it is now.
fn finest(folder: &Path) -> Option<(String, u32)> {
    let mut found: Option<(String, u32, u32)> = None;
    // By name, so that of two with as many steps the same one is always chosen.
    let mut names: Vec<String> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| plain(name))
        .collect();
    names.sort();
    for name in names {
        let dir = folder.join(&name);
        let (Some(now), Some(max)) = (
            number(&dir.join("brightness")),
            number(&dir.join("max_brightness")),
        ) else {
            continue;
        };
        if max > 0 && found.as_ref().is_none_or(|(_, _, most)| max > *most) {
            found = Some((name, now, max));
        }
    }
    found.map(|(name, now, _)| (name, now))
}

/// A name that cannot lead anywhere else when it is made part of a path or sent to logind.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
        && !name.starts_with('.')
}

fn number(path: &Path) -> Option<u32> {
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(LONGEST)
        .read_to_string(&mut text)
        .ok()?;
    text.trim().parse().ok()
}

#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod tests;
