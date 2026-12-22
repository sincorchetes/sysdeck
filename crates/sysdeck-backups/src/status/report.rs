//! What `Status` of the service says, as the panel knows it: one row for each volume of the list, the
//! runs that a crash left, and what could not be understood. **The lines come from another program**
//! and are bounded and read strictly: a line that is not one is counted and never takes the others
//! with it, and a word that is not known is `Unknown`, never one of the known ones.
//!
//! ```text
//! volume <vg>/<lv>   or   volume zfs:<pool>/<dataset>   or   volume btrfs:<uuid>/<subvolume>
//! calendar <source> state=<word> late=<no|seconds> ok=<time|-> failed=<time|-> last=<time|-> next=<now|seconds>
//! calendar <source> state=unreadable
//! calendar unavailable profile
//! run <id> alive|left|unknown
//! ```

use sysdeck_backup_snap::Source;

mod maintenance;

pub use maintenance::{Maintenance, MaintenanceState, Verdict};

/// The most lines that are read; what is over is counted.
pub const MOST_LINES: usize = 256;
/// The longest line that is read.
pub const MOST_LINE: usize = 512;

/// How the last attempt of a volume ended (`sysdeck-backup-state`, `Standing`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    New,
    Current,
    /// The disk of the repository is away.
    Offline,
    Busy,
    Failing,
    /// Something that is not the pinned repository is where it should be.
    PinError,
    /// The record of the volume cannot be read.
    Unreadable,
    /// A word that this panel does not know.
    Unknown,
}

impl Standing {
    pub fn from_word(word: &str) -> Self {
        match word {
            "new" => Self::New,
            "current" => Self::Current,
            "offline" => Self::Offline,
            "busy" => Self::Busy,
            "failing" => Self::Failing,
            "pin-error" => Self::PinError,
            "unreadable" => Self::Unreadable,
            _ => Self::Unknown,
        }
    }

    /// The word of the catalog for it.
    pub fn key(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Current => "current",
            Self::Offline => "offline",
            Self::Busy => "busy",
            Self::Failing => "failing",
            Self::PinError => "pin_error",
            Self::Unreadable => "unreadable",
            Self::Unknown => "unknown",
        }
    }
}

/// When a copy is due again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Now,
    In(u64),
}

/// What the calendar says of a volume. Times are seconds since the epoch, of the wall clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calendar {
    pub standing: Standing,
    /// For how many seconds the last good copy is past its age; `None` is not late.
    pub late: Option<u64>,
    pub ok: Option<u64>,
    pub failed: Option<u64>,
    pub last: Option<u64>,
    pub next: Option<Next>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// `vg/lv`.
    pub name: String,
    /// `None` while the calendar cannot say (its profile cannot be used).
    pub calendar: Option<Calendar>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Runs {
    pub alive: u32,
    pub left: u32,
    pub unknown: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub rows: Vec<Row>,
    pub runs: Runs,
    /// The profile of the calendar cannot be used: nothing is scheduled.
    pub profile_unavailable: bool,
    /// Lines that were not understood.
    pub ignored: u32,
    /// There were more lines than are read.
    pub truncated: bool,
    /// How the maintenance of the repository stands, if the service said it (once: a second line is one that
    /// was not understood).
    pub maintenance: Option<Maintenance>,
}

/// A source as the service writes it, by the rules of the service itself (`Source::parse`: `vg/lv`, or
/// `zfs:pool/dataset`), so that the panel and the service cannot disagree on what a name is.
fn volume(text: &str) -> Option<&str> {
    Source::parse(text).ok().map(|_| text)
}

fn field<'a>(token: Option<&'a str>, key: &str) -> Option<&'a str> {
    token?.strip_prefix(key)?.strip_prefix('=')
}

fn number(text: &str) -> Option<u64> {
    (!text.is_empty() && text.len() <= 20 && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn time(text: &str) -> Option<Option<u64>> {
    if text == "-" {
        Some(None)
    } else {
        number(text).map(Some)
    }
}

/// The calendar of one volume: `state=` and, but for an unreadable record, five more fields.
fn calendar(tokens: &mut std::str::SplitWhitespace<'_>) -> Option<Calendar> {
    let standing = Standing::from_word(field(tokens.next(), "state")?);
    if standing == Standing::Unreadable {
        return tokens.next().is_none().then_some(Calendar {
            standing,
            late: None,
            ok: None,
            failed: None,
            last: None,
            next: None,
        });
    }
    let late = match field(tokens.next(), "late")? {
        "no" => None,
        seconds => Some(number(seconds)?),
    };
    let ok = time(field(tokens.next(), "ok")?)?;
    let failed = time(field(tokens.next(), "failed")?)?;
    let last = time(field(tokens.next(), "last")?)?;
    let next = match field(tokens.next(), "next")? {
        "now" => Next::Now,
        seconds => Next::In(number(seconds)?),
    };
    tokens.next().is_none().then_some(Calendar {
        standing,
        late,
        ok,
        failed,
        last,
        next: Some(next),
    })
}

enum Line {
    Volume(String),
    Calendar(String, Calendar),
    NoProfile,
    Run(&'static str),
    Maintenance(Maintenance),
}

fn read(line: &str) -> Option<Line> {
    if line.len() > MOST_LINE || line.chars().any(char::is_control) {
        return None;
    }
    let mut tokens = line.split(' ');
    let rest = line.split_once(' ').map(|(_, rest)| rest)?;
    match tokens.next()? {
        "volume" => Some(Line::Volume(volume(rest)?.to_owned())),
        "maintenance" => Some(Line::Maintenance(maintenance::read(rest)?)),
        "calendar" if rest == "unavailable profile" => Some(Line::NoProfile),
        "calendar" => {
            let (name, fields) = rest.split_once(' ')?;
            let calendar = calendar(&mut fields.split_whitespace())?;
            Some(Line::Calendar(volume(name)?.to_owned(), calendar))
        }
        "run" => {
            let (id, how) = rest.split_once(' ')?;
            let id_ok = id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
            match (id_ok, how) {
                (true, "alive") => Some(Line::Run("alive")),
                (true, "left") => Some(Line::Run("left")),
                (true, "unknown") => Some(Line::Run("unknown")),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Reads the lines of `Status`. A volume of the list has its row; a calendar line for a volume that
/// the list does not hold is a row too (the list is read before the calendar and can change).
pub fn parse(lines: &[String]) -> Report {
    let mut report = Report {
        truncated: lines.len() > MOST_LINES,
        ..Report::default()
    };
    let mut calendars: Vec<(String, Calendar)> = Vec::new();
    for line in lines.iter().take(MOST_LINES) {
        match read(line) {
            Some(Line::Volume(name)) => report.rows.push(Row {
                name,
                calendar: None,
            }),
            Some(Line::Calendar(name, calendar)) => calendars.push((name, calendar)),
            Some(Line::NoProfile) => report.profile_unavailable = true,
            Some(Line::Maintenance(said)) if report.maintenance.is_none() => {
                report.maintenance = Some(said);
            }
            Some(Line::Maintenance(_)) => report.ignored += 1,
            Some(Line::Run("alive")) => report.runs.alive += 1,
            Some(Line::Run("left")) => report.runs.left += 1,
            Some(Line::Run(_)) => report.runs.unknown += 1,
            None => report.ignored += 1,
        }
    }
    for (name, calendar) in calendars {
        match report.rows.iter_mut().find(|row| row.name == name) {
            Some(row) => row.calendar = Some(calendar),
            None => report.rows.push(Row {
                name,
                calendar: Some(calendar),
            }),
        }
    }
    report
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_btrfs;

#[cfg(test)]
mod tests_maintenance;
