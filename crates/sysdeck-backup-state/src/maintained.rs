//! What the last round of maintenance of the repository left: when it ended, how, and what its check
//! and its restore test said. The round has no volume of its own (it works on the repository, not on a
//! source), so this is not a `VolumeState`: it is one record, in the folder of the unit of maintenance,
//! which the service of the backups reads to say that all is not well even when every volume copied.
//!
//! One short line with a fixed order, `0644` (a time and four words: nothing in it is private), written
//! beside and renamed over and synced, and read back as strictly as the other records.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;

use crate::error::StateError;

/// A record is one short line.
const MAX_FILE: u64 = 256;

/// Where the round of maintenance leaves its word, a file in the `StateDirectory=` of its unit: the
/// program writes it and the service of the backups reads it.
pub const MAINTAINED_FILE: &str = "/var/lib/sysdeck-backup-maintain/last";

/// How the round ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// All went well.
    Well,
    /// Another run held the repository: nothing was wrong, the next round does it.
    Later,
    /// A guard, a check or a restore test says somebody should look.
    Attention,
    /// The disk or the destination failed in the middle of the round.
    Interrupted,
}

/// What a step that may not have run said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Failed,
    /// It was not asked for, or an earlier step stopped the round.
    NotRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Maintained {
    /// Unix seconds when the round ended.
    pub at: u64,
    pub how: How,
    pub check: Verdict,
    pub restore: Verdict,
}

impl How {
    fn word(self) -> &'static str {
        match self {
            Self::Well => "well",
            Self::Later => "later",
            Self::Attention => "attention",
            Self::Interrupted => "interrupted",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        [Self::Well, Self::Later, Self::Attention, Self::Interrupted]
            .into_iter()
            .find(|how| how.word() == word)
    }
}

impl Verdict {
    /// The word of the record and of `Status`: `ok`, `failed` or `-`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "failed",
            Self::NotRun => "-",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        [Self::Ok, Self::Failed, Self::NotRun]
            .into_iter()
            .find(|v| v.word() == word)
    }
}

impl Maintained {
    /// Whether somebody should be told: the round found something wrong, or was cut. A round that was
    /// held back by a run (`Later`) is not a problem.
    pub fn is_failing(&self) -> bool {
        matches!(self.how, How::Attention | How::Interrupted)
    }

    pub fn encode(&self) -> String {
        format!(
            "maintained at={} how={} check={} restore={}\n",
            self.at,
            self.how.word(),
            self.check.word(),
            self.restore.word()
        )
    }

    /// Exactly what `encode` makes: one line, one space between the words, nothing after it.
    pub fn decode(text: &str) -> Result<Self, StateError> {
        let bad = StateError::Malformed("not a record of the last maintenance");
        let line = text
            .strip_suffix('\n')
            .filter(|l| !l.contains('\n'))
            .ok_or(bad)?;
        let mut words = line.split(' ');
        words.next().filter(|w| *w == "maintained").ok_or(bad)?;
        let mut field = |name: &str| -> Result<&str, StateError> {
            words
                .next()
                .and_then(|w| w.strip_prefix(name))
                .and_then(|w| w.strip_prefix('='))
                .ok_or(bad)
        };
        let (at, how) = (field("at")?, field("how")?);
        let (check, restore) = (field("check")?, field("restore")?);
        if words.next().is_some() {
            return Err(bad);
        }
        let plain = !at.is_empty()
            && at.len() <= 20
            && at.bytes().all(|b| b.is_ascii_digit())
            && (at == "0" || !at.starts_with('0'));
        Ok(Self {
            at: plain.then(|| at.parse().ok()).flatten().ok_or(bad)?,
            how: How::parse(how).ok_or(bad)?,
            check: Verdict::parse(check).ok_or(bad)?,
            restore: Verdict::parse(restore).ok_or(bad)?,
        })
    }
}

/// `None` when no round ever wrote one. A link in the place of the file is not followed.
pub fn read_maintained(path: &Path) -> Result<Option<Maintained>, StateError> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(StateError::Io),
    };
    let mut text = String::new();
    // No more than a record can be is read: what is longer is cut, and a cut line is not a record.
    file.take(MAX_FILE)
        .read_to_string(&mut text)
        .map_err(|_| StateError::Io)?;
    Maintained::decode(&text).map(Some)
}

/// Writes the record beside the file, syncs it, renames it over and syncs the folder.
pub fn write_maintained(path: &Path, record: &Maintained) -> Result<(), StateError> {
    let mut staged = path.as_os_str().to_owned();
    staged.push(".new");
    let staged = PathBuf::from(staged);
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o644)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(&staged)
        .map_err(|_| StateError::Io)?;
    // Set after the open: the mode of `open` is cut by the `umask` of the unit, which may be `0077`, and
    // the user of the service of the backups has to be able to read what is written here.
    file.set_permissions(Permissions::from_mode(0o644))
        .and_then(|()| file.write_all(record.encode().as_bytes()))
        .and_then(|()| file.sync_all())
        .map_err(|_| StateError::Io)?;
    fs::rename(&staged, path).map_err(|_| StateError::Io)?;
    let folder = path.parent().ok_or(StateError::Io)?;
    File::open(folder)
        .and_then(|f| f.sync_all())
        .map_err(|_| StateError::Io)
}
