//! Dims the screen before it locks, and gives its light back to whoever comes back.
//!
//! Only the backlight of a screen built into the machine can be dimmed this way: a monitor on a
//! cable has none. The light is read from `/sys/class/backlight` and set through logind
//! (`SetBrightness` of the session), which is how a program with no privileges does it; nothing
//! is written to `/sys`. What comes from `/sys` is bounded before it is used.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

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
}

impl Default for Dimmer {
    fn default() -> Self {
        Self::at(BACKLIGHTS)
    }
}

impl Dimmer {
    pub fn at(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            dimmed: None,
        }
    }

    pub fn is_dimmed(&self) -> bool {
        self.dimmed.is_some()
    }

    /// Lowers the light, once: dimmed again while dimmed is not dimmed twice, which would lose
    /// the light to give back. Nothing happens on a machine with no backlight.
    pub(super) async fn dim(&mut self, system: &Connection) -> zbus::Result<()> {
        if self.dimmed.is_some() {
            return Ok(());
        }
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
        let Some(dimmed) = self.dimmed.take() else {
            return Ok(());
        };
        if number(&self.folder.join(&dimmed.name).join("brightness")) != Some(dimmed.to) {
            return Ok(());
        }
        set(system, &dimmed.name, dimmed.before).await
    }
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
mod tests;
