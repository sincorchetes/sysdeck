//! What a copy leaves out (`docs/design/backups.md`, "The exclusions"). A list that is always
//! applied, which nobody can take away, and a file of root's, `/etc/sysdeck/backup-exclude`, that
//! adds to it:
//!
//! ```text
//! # <vg/lv, zfs:pool/dataset, btrfs:<uuid>/<subvolume> or *>: <pattern>
//! *: *.swp
//! vg0/home: /downloads
//! zfs:tank/home: /cache
//! ```
//!
//! It is read as strictly as the other files of root's, and **a file that is there and is wrong
//! stops the copy**: a mistake in what is left out could put what was meant to stay out (secrets,
//! a tree of build products) into the repository without anybody noticing, and a copy that does
//! not happen is told. The patterns are those of the library, `!` is refused (it would turn an
//! exclusion into an inclusion), and so is a pattern that leaves out **everything**.
//! Nothing of this crosses the socket and no pattern is ever written to the journal: only counts.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::OFlags;
use sysdeck_backup_repo::Pattern;
use sysdeck_backup_snap::{LvmName, Source};

/// Left out of every volume, whatever the file says: rebuilt from the configuration, or made to be
/// thrown away. Anchored at the root of the snapshot, so a `tmp` inside a tree of data is kept.
pub const BUILT_IN: [&str; 4] = ["/nix/store", "/var/cache", "/tmp", "/var/tmp"];

/// Listed patterns in all; with the fixed ones they are within what the library takes.
const MAX_LINES: usize = 128;
/// Not a byte more than 128 patterns can be.
const MAX_FILE: u64 = 128 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExcludeError {
    Unreadable,
    Malformed(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    All,
    Source(Source),
}

/// The lines of the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exclusions {
    listed: Vec<(Scope, Pattern)>,
}

/// What one copy leaves out, and how many of each kind, which is all that is ever said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub patterns: Vec<Pattern>,
    pub built_in: usize,
    pub listed: usize,
}

/// A pattern made only of `*` and `/` leaves out everything (`*`, `**`, `/`, `/*`, `/**`).
fn leaves_out_everything(pattern: &str) -> bool {
    pattern.chars().all(|c| c == '*' || c == '/')
}

fn line(text: &str) -> Result<(Scope, Pattern), ExcludeError> {
    let bad = |why| ExcludeError::Malformed(why);
    let (scope, pattern) = text
        .split_once(": ")
        .ok_or(bad("a line is <vg/lv or *>: <pattern>"))?;
    let scope = match scope {
        "*" => Scope::All,
        other => Scope::Source(Source::parse(other).map_err(|_| {
            bad("a scope is *, vg/lv, zfs:pool/dataset or btrfs:<uuid>/<subvolume>")
        })?),
    };
    if pattern.trim() != pattern {
        return Err(bad("a pattern has no space at its ends"));
    }
    if leaves_out_everything(pattern) {
        return Err(bad("a pattern that leaves out everything"));
    }
    let pattern = Pattern::new(pattern).map_err(|_| bad("a pattern of the library"))?;
    Ok((scope, pattern))
}

/// Exactly the lines: `#` starts a comment, blank lines are nothing, a line given twice, more than
/// 128 lines or a carriage return are errors.
pub fn parse(text: &str) -> Result<Exclusions, ExcludeError> {
    let mut listed: Vec<(Scope, Pattern)> = Vec::new();
    for text in text
        .split('\n')
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let entry = line(text)?;
        if listed.contains(&entry) {
            return Err(ExcludeError::Malformed("a line is given once"));
        }
        if listed.len() == MAX_LINES {
            return Err(ExcludeError::Malformed("at most 128 lines"));
        }
        listed.push(entry);
    }
    Ok(Exclusions { listed })
}

/// No file is only the fixed list. A link is not followed, and a file longer than any list can be
/// is refused before it is read.
pub fn load(path: &Path) -> Result<Exclusions, ExcludeError> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Exclusions::default()),
        Err(_) => return Err(ExcludeError::Unreadable),
    };
    let mut text = String::new();
    file.take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .map_err(|_| ExcludeError::Unreadable)?;
    if text.len() as u64 > MAX_FILE {
        return Err(ExcludeError::Malformed("the list is shorter"));
    }
    parse(&text)
}

impl Exclusions {
    /// The fixed list, then what is for every volume, then what is for this one.
    pub fn for_volume(&self, vg: &LvmName, lv: &LvmName) -> Applied {
        self.for_source(&Source::lvm(vg, lv))
    }

    /// The same for any source: a volume or a dataset.
    pub fn for_source(&self, source: &Source) -> Applied {
        let mut patterns: Vec<Pattern> = BUILT_IN
            .iter()
            .filter_map(|p| Pattern::new(p).ok())
            .collect();
        let built_in = patterns.len();
        let mine = |scope: &Scope| match scope {
            Scope::All => true,
            Scope::Source(listed) => listed == source,
        };
        patterns.extend(
            self.listed
                .iter()
                .filter(|(scope, _)| mine(scope))
                .map(|(_, p)| p.clone()),
        );
        Applied {
            listed: patterns.len().saturating_sub(built_in),
            patterns,
            built_in,
        }
    }
}
