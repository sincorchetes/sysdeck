//! Resource limits of a unit that sysdeck sets: a fixed set of properties, each with a
//! range, and the small language the user types them in (`mem 2G`, `cpu 200`, `io none`).
//!
//! A value outside its range is refused here, before anything is sent to systemd, so
//! what reaches it is always one of these five properties with a sane number.

use crate::usage::accounted;

/// `MemoryMax` and `MemoryHigh` below this would starve almost anything of memory.
pub const MIN_MEMORY: u64 = 1024 * 1024;
/// The range of `CPUWeight` and `IOWeight`.
pub const WEIGHTS: std::ops::RangeInclusive<u64> = 1..=10_000;

/// What can be limited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKind {
    /// Share of the CPU against its siblings; 100 is the default.
    CpuWeight,
    /// Share of the disk against its siblings; 100 is the default.
    IoWeight,
    /// The most memory it may use: past it, the kernel kills inside it.
    MemoryMax,
    /// Past this the kernel throttles it and reclaims, but does not kill.
    MemoryHigh,
    /// The most processes and threads it may have.
    TasksMax,
}

impl LimitKind {
    pub const ALL: [LimitKind; 5] = [
        LimitKind::CpuWeight,
        LimitKind::IoWeight,
        LimitKind::MemoryMax,
        LimitKind::MemoryHigh,
        LimitKind::TasksMax,
    ];

    /// The systemd property that holds it.
    pub fn property(self) -> &'static str {
        match self {
            LimitKind::CpuWeight => "CPUWeight",
            LimitKind::IoWeight => "IOWeight",
            LimitKind::MemoryMax => "MemoryMax",
            LimitKind::MemoryHigh => "MemoryHigh",
            LimitKind::TasksMax => "TasksMax",
        }
    }

    /// The word the user types for it.
    pub fn word(self) -> &'static str {
        match self {
            LimitKind::CpuWeight => "cpu",
            LimitKind::IoWeight => "io",
            LimitKind::MemoryMax => "mem",
            LimitKind::MemoryHigh => "high",
            LimitKind::TasksMax => "tasks",
        }
    }

    pub fn from_word(word: &str) -> Option<LimitKind> {
        LimitKind::ALL.into_iter().find(|kind| kind.word() == word)
    }

    /// Whether the value is an amount of memory, which may carry a unit (`2G`).
    pub fn is_memory(self) -> bool {
        matches!(self, LimitKind::MemoryMax | LimitKind::MemoryHigh)
    }
}

/// One limit to set. No value takes the limit off: systemd's "infinity", or the default
/// share for the weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub kind: LimitKind,
    pub value: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LimitError {
    /// Nothing was typed.
    Empty,
    /// The first word is not one of the five.
    UnknownKind(String),
    /// The kind has no value after it.
    MissingValue(LimitKind),
    /// The value is not a number, or has a unit that does not fit the kind.
    BadValue(String),
    /// The number is outside what systemd takes for the kind.
    OutOfRange(LimitKind),
}

impl std::fmt::Display for LimitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("nothing to set"),
            Self::UnknownKind(word) => write!(f, "{word:?} is not a limit sysdeck sets"),
            Self::MissingValue(kind) => write!(f, "{} needs a value", kind.word()),
            Self::BadValue(text) => write!(f, "{text:?} is not a value for that limit"),
            Self::OutOfRange(kind) => write!(f, "that is out of range for {}", kind.word()),
        }
    }
}

impl std::error::Error for LimitError {}

impl Limit {
    /// A limit with a value inside the range of its kind, or none to take it off.
    pub fn new(kind: LimitKind, value: Option<u64>) -> Result<Limit, LimitError> {
        let fits = match (kind, value) {
            (_, None) => true,
            (LimitKind::CpuWeight | LimitKind::IoWeight, Some(v)) => WEIGHTS.contains(&v),
            (LimitKind::MemoryMax | LimitKind::MemoryHigh, Some(v)) => {
                (MIN_MEMORY..u64::MAX).contains(&v)
            }
            (LimitKind::TasksMax, Some(v)) => (1..u64::MAX).contains(&v),
        };
        fits.then_some(Limit { kind, value })
            .ok_or(LimitError::OutOfRange(kind))
    }

    /// What goes over D-Bus: systemd's marker for "not set" is the biggest number.
    pub fn raw(self) -> u64 {
        self.value.unwrap_or(u64::MAX)
    }

    /// Reads what the user typed: a kind, then a number or `none`. `mem 2G`, `cpu 200`,
    /// `tasks 512`, `high none`.
    pub fn parse(text: &str) -> Result<Limit, LimitError> {
        let mut words = text.split_whitespace();
        let kind = words.next().ok_or(LimitError::Empty)?;
        let kind = LimitKind::from_word(&kind.to_lowercase())
            .ok_or_else(|| LimitError::UnknownKind(kind.to_owned()))?;
        let value = words.next().ok_or(LimitError::MissingValue(kind))?;
        if let Some(extra) = words.next() {
            return Err(LimitError::BadValue(extra.to_owned()));
        }
        Limit::new(kind, number(kind, value)?)
    }
}

/// The value as a number; `None` for the words that take the limit off.
fn number(kind: LimitKind, text: &str) -> Result<Option<u64>, LimitError> {
    let text = text.to_lowercase();
    if ["none", "default", "off", "unset"].contains(&text.as_str()) {
        return Ok(None);
    }
    let bad = || LimitError::BadValue(text.clone());
    let (digits, unit) = match text.find(|c: char| !c.is_ascii_digit()) {
        Some(at) => text.split_at(at),
        None => (text.as_str(), ""),
    };
    let amount: u64 = digits.parse().map_err(|_| bad())?;
    let factor = match unit {
        "" => 1,
        "k" | "kb" | "kib" if kind.is_memory() => 1 << 10,
        "m" | "mb" | "mib" if kind.is_memory() => 1 << 20,
        "g" | "gb" | "gib" if kind.is_memory() => 1 << 30,
        "t" | "tb" | "tib" if kind.is_memory() => 1 << 40,
        _ => return Err(bad()),
    };
    amount.checked_mul(factor).map(Some).ok_or_else(bad)
}

/// What a unit is limited to now, as systemd reports it: `None` where it is not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits {
    pub cpu_weight: Option<u64>,
    pub io_weight: Option<u64>,
    pub memory_max: Option<u64>,
    pub memory_high: Option<u64>,
    pub tasks_max: Option<u64>,
}

impl Limits {
    /// Builds it from the raw properties, turning systemd's "not set" into `None`.
    pub fn from_raw(
        cpu_weight: u64,
        io_weight: u64,
        memory_max: u64,
        memory_high: u64,
        tasks_max: u64,
    ) -> Self {
        Self {
            cpu_weight: accounted(cpu_weight),
            io_weight: accounted(io_weight),
            memory_max: accounted(memory_max),
            memory_high: accounted(memory_high),
            tasks_max: accounted(tasks_max),
        }
    }

    pub fn of(&self, kind: LimitKind) -> Option<u64> {
        match kind {
            LimitKind::CpuWeight => self.cpu_weight,
            LimitKind::IoWeight => self.io_weight,
            LimitKind::MemoryMax => self.memory_max,
            LimitKind::MemoryHigh => self.memory_high,
            LimitKind::TasksMax => self.tasks_max,
        }
    }
}

#[cfg(test)]
mod tests;
