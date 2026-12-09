//! Whether the machine has a mandatory access control (SELinux or AppArmor) and whether a
//! running service is confined by it.
//!
//! Documented exception to "everything goes through D-Bus and systemd" (see AGENTS.md): neither
//! has a D-Bus API, so this reads, read-only and unprivileged, `/sys/kernel/security/lsm`,
//! `/sys/fs/selinux/enforce` and `/proc/<pid>/attr/current` of the service's main process, and (`status`)
//! `/sys/fs/selinux/policyvers`, `/etc/selinux/config`, `/sys/module/apparmor/parameters/enabled`
//! and `/proc/self/attr/current`.
//! Every file is read up to 256 bytes, only regular files are opened, and what is shown is
//! cleaned. The paths are taken under a root so tests use a tree of their own.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use crate::units::clean;

mod booleans;
mod status;
pub use booleans::{Boolean, SELINUX_BOOLEANS, booleans, booleans_in, one, valid_name};
pub use status::{Status, status};

/// Where SELinux says (and is told) whether it enforces, under the root of the system.
pub const SELINUX_ENFORCE: &str = "sys/fs/selinux/enforce";

const MAX_BYTES: u64 = 256;

/// The access control the kernel runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mac {
    #[default]
    None,
    SeLinux {
        enforcing: bool,
    },
    AppArmor,
}

impl Mac {
    pub fn name(self) -> &'static str {
        match self {
            Mac::None => "none",
            Mac::SeLinux { enforcing: true } => "selinux",
            Mac::SeLinux { enforcing: false } => "selinux_permissive",
            Mac::AppArmor => "apparmor",
        }
    }
}

/// What the kernel runs. When both are listed, SELinux is the one that decides.
pub fn detect(root: &Path) -> Mac {
    let lsm = read(&root.join("sys/kernel/security/lsm")).unwrap_or_default();
    let has = |name: &str| lsm.split(',').any(|l| l.trim() == name);
    if has("selinux") {
        let enforce = read(&root.join(SELINUX_ENFORCE)).unwrap_or_default();
        return Mac::SeLinux {
            enforcing: enforce.trim() == "1",
        };
    }
    if has("apparmor") {
        return Mac::AppArmor;
    }
    Mac::None
}

/// The label of a process, if the kernel gives it.
pub fn label(root: &Path, pid: u32) -> Option<String> {
    let path: PathBuf = root.join(format!("proc/{pid}/attr/current"));
    let text = read(&path)?;
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!text.is_empty()).then(|| clean(text))
}

/// Whether the label confines the process. `None` when there is no access control to say.
pub fn confined(mac: Mac, label: &str) -> Option<bool> {
    match mac {
        Mac::None => None,
        // Permissive logs what it would refuse and refuses nothing.
        Mac::SeLinux { enforcing } => {
            let kind = label.split(':').nth(2)?;
            Some(enforcing && !kind.starts_with("unconfined"))
        }
        Mac::AppArmor => {
            let label = label.trim();
            Some(label.ends_with("(enforce)") && label != "unconfined")
        }
    }
}

pub(super) fn read(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests;
