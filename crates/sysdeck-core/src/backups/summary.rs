//! How the system backups stand **as a whole**, for whoever may only be told that and not what
//! (`docs/design/backups.md`, "State and alarms"): the bar and the notices of a person's session. It
//! is made of numbers, one byte of a closed list and a flag, **so there is no way to put a name, a
//! path, an error or any text in it**: it cannot say which volume, dataset or subvolume is late, only
//! how many, and the panel, which asks polkit, is where to look for the rest.
//!
//! On the bus it is one structure of plain numbers, `Wire`; what reads it from there goes through
//! `Summary::from_wire`, which refuses what the service would never say (an unknown state, more
//! sources than a list may have, a count that is more than the sources, an age with no copy).

/// The most sources of a list of root's (`sysdeck_backup_snap::volumes::MAX_VOLUMES`): no count of
/// the summary is more.
pub const MOST_SOURCES: u32 = 256;

/// How bad it is, the worst of what there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Health {
    /// Nothing is backed up: no source is listed.
    #[default]
    None,
    /// Every source has been copied as often as its profile asks, or has not been tried yet.
    Ok,
    /// A source is late (past the age its profile allows) or its disk is away.
    Warn,
    /// A source fails, another repository is where the pinned one should be, a record cannot be read,
    /// or what decides the calendar (the list, the profile) cannot be.
    Error,
}

impl Health {
    fn byte(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Ok => 1,
            Self::Warn => 2,
            Self::Error => 3,
        }
    }

    fn of_byte(byte: u8) -> Result<Self, SummaryError> {
        match byte {
            0 => Ok(Self::None),
            1 => Ok(Self::Ok),
            2 => Ok(Self::Warn),
            3 => Ok(Self::Error),
            _ => Err(SummaryError("a state that is not on the list")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub health: Health,
    /// A run is going now.
    pub running: bool,
    /// How long ago was the **oldest** last good copy among the sources that have one: the most that
    /// a source has gone without, which is what "the last backup was N hours ago" must not hide.
    pub oldest_good_seconds: Option<u64>,
    pub sources: u32,
    /// Sources past the age that their profile allows.
    pub late: u32,
    /// Sources whose last attempt failed, found another repository, or whose record cannot be read.
    pub failing: u32,
    /// Sources whose last attempt found the disk away.
    pub offline: u32,
    /// Sources that have never had a good copy.
    pub never: u32,
}

/// `(health, running, has an age, the age, sources, late, failing, offline, never)`.
pub type Wire = (u8, bool, bool, u64, u32, u32, u32, u32, u32);

/// What the service would never say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SummaryError(pub &'static str);

impl Summary {
    pub fn to_wire(self) -> Wire {
        (
            self.health.byte(),
            self.running,
            self.oldest_good_seconds.is_some(),
            self.oldest_good_seconds.unwrap_or(0),
            self.sources,
            self.late,
            self.failing,
            self.offline,
            self.never,
        )
    }

    pub fn from_wire(wire: Wire) -> Result<Self, SummaryError> {
        let (health, running, has_age, age, sources, late, failing, offline, never) = wire;
        let health = Health::of_byte(health)?;
        if sources > MOST_SOURCES {
            return Err(SummaryError("more sources than a list may have"));
        }
        if [late, failing, offline, never].iter().any(|n| *n > sources) {
            return Err(SummaryError("a count of more than the sources"));
        }
        if !has_age && age != 0 {
            return Err(SummaryError("an age with no copy"));
        }
        if health == Health::None && sources != 0 {
            return Err(SummaryError("nothing backed up, and sources"));
        }
        Ok(Self {
            health,
            running,
            oldest_good_seconds: has_age.then_some(age),
            sources,
            late,
            failing,
            offline,
            never,
        })
    }
}
