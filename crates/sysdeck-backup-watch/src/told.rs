//! When each kind of notice was told last, kept in a small file of the user's own state so that a new
//! session, or a service that restarts, does not tell the same thing again within the day. The file is
//! bounded and read strictly: **one that is not what this wrote is as if there were none**, which
//! errs on the side of telling once more, never of being silent.

use std::{
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use rustix::fs::OFlags;

/// A notice of one kind is told again no sooner than this.
pub const DAY: u64 = 24 * 60 * 60;
/// The most that is read of the file: more than the longest that can be valid (four lines of 29, 26, 31 and 27
/// bytes), so anything longer is read cut and refused, and never allocated.
const MOST_BYTES: u64 = 128;
const FILE: &str = "told";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Told {
    /// When a backup that fails was told.
    pub failing: Option<u64>,
    /// When a backup that is late was told.
    pub late: Option<u64>,
    /// When a check or a restore test of the repository that found the data bad was told.
    pub integrity: Option<u64>,
    /// When the maintenance that had stopped was told.
    pub stale: Option<u64>,
}

/// Whether something told at `at` may be told again at `now`. A time that is in the future (the clock
/// was set back) is not a reason to be silent for longer than a day.
pub fn due(at: Option<u64>, now: u64) -> bool {
    at.is_none_or(|at| at > now.saturating_add(DAY) || now.saturating_sub(at) >= DAY)
}

impl Told {
    pub fn render(&self) -> String {
        let mut text = String::new();
        if let Some(at) = self.failing {
            text.push_str(&format!("failing {at}\n"));
        }
        if let Some(at) = self.late {
            text.push_str(&format!("late {at}\n"));
        }
        if let Some(at) = self.integrity {
            text.push_str(&format!("integrity {at}\n"));
        }
        if let Some(at) = self.stale {
            text.push_str(&format!("stale {at}\n"));
        }
        text
    }

    /// `None` for anything that `render` would not have made: another word, a number that is not
    /// plain, a kind twice, or an empty line.
    pub fn parse(text: &str) -> Option<Self> {
        let mut told = Self::default();
        for line in text.lines() {
            let (kind, at) = line.split_once(' ')?;
            let at: u64 = at.parse().ok()?;
            let slot = match kind {
                "failing" => &mut told.failing,
                "late" => &mut told.late,
                "integrity" => &mut told.integrity,
                "stale" => &mut told.stale,
                _ => return None,
            };
            if slot.replace(at).is_some() {
                return None;
            }
        }
        (told.render() == text).then_some(told)
    }
}

/// The file in the folder of the state of the user.
pub struct Store {
    file: PathBuf,
}

impl Store {
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            file: folder.join(FILE),
        }
    }

    pub fn load(&self) -> Told {
        let read = || -> io::Result<String> {
            let mut text = String::new();
            OpenOptions::new()
                .read(true)
                .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
                .open(&self.file)?
                .take(MOST_BYTES)
                .read_to_string(&mut text)?;
            Ok(text)
        };
        read()
            .ok()
            .and_then(|text| Told::parse(&text))
            .unwrap_or_default()
    }

    /// Written whole beside the file and put in its place, so it is never half written.
    pub fn save(&self, told: &Told) -> io::Result<()> {
        let beside = self.file.with_extension("new");
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
            .open(&beside)?;
        file.write_all(told.render().as_bytes())?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.sync_all()?;
        fs::rename(&beside, &self.file)
    }
}

/// The folder of the state of the user, `sysdeck` in `$XDG_STATE_HOME` (which has to be an absolute path)
/// or in `~/.local/state`: the only place that the service may write.
pub fn state_folder(xdg_state_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let base = xdg_state_home
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(base.join("sysdeck"))
}
