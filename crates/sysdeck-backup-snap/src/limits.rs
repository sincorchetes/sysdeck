//! Sizing and space rules (docs/design/backups.md, "Block consistency"). Pure: numbers in, a
//! verdict out. LVM does not refuse an oversized classic snapshot (it silently makes it smaller),
//! so the size and the free space are **ours** to check, before `lvcreate`.

use crate::volume::{Inspection, Layer};

pub const GIB: u64 = 1 << 30;
const SECTOR: u64 = 512;

/// A use level in tenths of a percent, 0 to 1000.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tenths(u16);

impl Tenths {
    pub fn new(tenths: u16) -> Option<Self> {
        (tenths <= 1000).then_some(Self(tenths))
    }

    pub fn percent(percent: u16) -> Self {
        Self(percent.saturating_mul(10).min(1000))
    }

    /// The level in tenths of a percent, 0 to 1000.
    pub fn get(self) -> u16 {
        self.0
    }
}

/// The two numbers of a thin pool, each on its own: metadata can fill with data fine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolUse {
    pub data: Tenths,
    pub meta: Tenths,
}

/// What the monitoring reads of a snapshot while the copy runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    /// `invalid` is `lv_snapshot_invalid`: LVM dropped it, and what is read from it is garbage.
    Classic {
        used: Tenths,
        invalid: bool,
    },
    Thin(PoolUse),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Invalid,
    Classic,
    ThinData,
    ThinMeta,
    /// The use could not be read: a copy that cannot be watched is not allowed to go on.
    Unwatched,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Fine,
    Warn(Space),
    Abort(Space),
}

/// Why no snapshot is made at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The volume group has less free space than the snapshot needs.
    NoRoom,
    /// A thin volume whose pool was not read.
    PoolUnknown,
    PoolData,
    PoolMeta,
}

/// The defaults of the record; each is a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub classic_floor: u64,
    pub classic_percent: u64,
    pub admit_data: Tenths,
    pub admit_meta: Tenths,
    pub classic_warn: Tenths,
    pub classic_abort: Tenths,
    pub data_warn: Tenths,
    pub data_abort: Tenths,
    pub meta_warn: Tenths,
    pub meta_abort: Tenths,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            classic_floor: 2 * GIB,
            classic_percent: 10,
            admit_data: Tenths::percent(80),
            admit_meta: Tenths::percent(70),
            classic_warn: Tenths::percent(75),
            classic_abort: Tenths::percent(90),
            data_warn: Tenths::percent(85),
            data_abort: Tenths::percent(92),
            meta_warn: Tenths::percent(80),
            meta_abort: Tenths::percent(88),
        }
    }
}

impl Limits {
    /// `max(2 GiB, 10%)` of the origin, never more than the origin, in whole sectors: `lvcreate`
    /// refuses a size that is not a multiple of 512 (found in the VM test, where 10% of a 320 MiB
    /// origin was 33554430 bytes).
    pub fn classic_size(&self, origin_bytes: u64) -> u64 {
        // A share that does not fit is more than the origin, which is the most that is given.
        let share = (origin_bytes / 100).saturating_mul(self.classic_percent);
        let sectors = share.max(self.classic_floor).div_ceil(SECTOR);
        sectors.saturating_mul(SECTOR).min(origin_bytes)
    }

    /// Before the snapshot: the size to make (`None` for thin), or why not.
    pub fn admit(&self, found: &Inspection) -> Result<Option<u64>, Refusal> {
        match found.layer {
            Layer::Classic => {
                let size = self.classic_size(found.bytes);
                if found.vg_free < size {
                    Err(Refusal::NoRoom)
                } else {
                    Ok(Some(size))
                }
            }
            Layer::Thin => {
                let pool = found.pool.ok_or(Refusal::PoolUnknown)?;
                if pool.data > self.admit_data {
                    Err(Refusal::PoolData)
                } else if pool.meta > self.admit_meta {
                    Err(Refusal::PoolMeta)
                } else {
                    Ok(None)
                }
            }
        }
    }

    /// During and after the copy. An abort comes before a warning, whatever the order of reading.
    pub fn judge(&self, usage: &Usage) -> Verdict {
        let readings = match usage {
            Usage::Classic { invalid: true, .. } => return Verdict::Abort(Space::Invalid),
            Usage::Classic { used, .. } => {
                vec![(Space::Classic, *used, self.classic_warn, self.classic_abort)]
            }
            Usage::Thin(pool) => vec![
                (Space::ThinData, pool.data, self.data_warn, self.data_abort),
                (Space::ThinMeta, pool.meta, self.meta_warn, self.meta_abort),
            ],
        };
        if let Some((space, ..)) = readings.iter().find(|(_, used, _, abort)| used >= abort) {
            Verdict::Abort(*space)
        } else if let Some((space, ..)) = readings.iter().find(|(_, used, warn, _)| used >= warn) {
            Verdict::Warn(*space)
        } else {
            Verdict::Fine
        }
    }
}
