//! What the panel shows, in its own terms. Everything read from a file is untrusted and is
//! cleaned and bounded on the way in (see `read`).

use crate::packages::Count;

/// The longest text kept from a file.
pub const MAX_TEXT: usize = 200;

/// A text from a file: control characters replaced, and bounded.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The distribution, from `os-release`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Os {
    /// `PRETTY_NAME`, or `NAME`.
    pub name: String,
    /// `ID`: lowercase, which is what picks the logo.
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cpu {
    pub model: String,
    pub vendor: String,
    /// Logical processors.
    pub threads: usize,
}

/// What the kernel says about one weakness of the CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// This CPU does not have it.
    NotAffected,
    /// It has it, and the kernel works around it.
    Mitigated,
    /// It has it and nothing covers it.
    Vulnerable,
    /// The kernel said something else.
    Unknown,
}

impl Status {
    /// How a line of `/sys/devices/system/cpu/vulnerabilities/*` starts for each state.
    pub fn of(line: &str) -> Self {
        if line.starts_with("Not affected") {
            Self::NotAffected
        } else if line.starts_with("Mitigation") {
            Self::Mitigated
        } else if line.starts_with("Vulnerable") || line.starts_with("Processor vulnerable") {
            Self::Vulnerable
        } else {
            Self::Unknown
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vulnerability {
    /// The name of the file: `spectre_v2`.
    pub name: String,
    pub status: Status,
    /// What the kernel says, whole.
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    pub os: Os,
    pub kernel: String,
    pub cpu: Cpu,
    /// Whether the processors run two threads each; the mitigations depend on it.
    pub smt: Option<bool>,
    /// The `mitigations=` of the kernel command line, if it has one.
    pub mitigations_arg: Option<String>,
    pub vulnerabilities: Vec<Vulnerability>,
    /// How many packages each manager of the machine has installed.
    pub packages: Vec<Count>,
}

impl Info {
    pub fn count(&self, status: Status) -> usize {
        self.vulnerabilities
            .iter()
            .filter(|v| v.status == status)
            .count()
    }

    /// Whether the mitigations were turned off on the command line.
    pub fn mitigations_off(&self) -> bool {
        self.mitigations_arg
            .as_deref()
            .is_some_and(|a| a.split(',').any(|w| w == "off"))
    }
}

#[cfg(test)]
mod tests;
