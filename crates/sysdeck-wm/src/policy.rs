//! The policy of the administrator: `/etc/sysdeck/wm-policy.conf`, read once when the compositor
//! starts, which turns off what the user's own files could turn on. It is for a machine that
//! is not the user's alone (a shared one, a kiosk, a managed fleet).
//!
//! ```text
//! clipboard-managers off    # the clipboard without a window is only for the programs of the session
//! screen-capture off        # nothing sees the screen: no screenshots, no recording, no sharing
//! user-programs off         # `exec` in wm.conf, at the start or in a binding, starts nothing
//! ```
//!
//! Everything is on when there is no file. **A policy must be trusted to count**: the file has to
//! be a plain file of root that nobody else can write, small, and with no mistake. One that is
//! not is **not ignored but obeyed in the strictest way** (everything off) and told in the
//! journal, because a policy that a mistake can undo is no policy.

use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::OnceLock;

use crate::rules::Problem;
use crate::wmconf::words::split;

/// Where the policy is, and the most it may weigh.
pub const FILE: &str = "/etc/sysdeck/wm-policy.conf";
const MOST_BYTES: u64 = 4096;
const MOST_LINE: usize = 128;
/// The owner that makes a policy trusted.
const ROOT: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// The clipboard without a window (`data-control`) for every program of the user.
    pub clipboard_managers: bool,
    /// Seeing the screen (`ext-image-copy-capture`).
    pub screen_capture: bool,
    /// Starting programs from `wm.conf`.
    pub user_programs: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            clipboard_managers: true,
            screen_capture: true,
            user_programs: true,
        }
    }
}

impl Policy {
    /// Everything off: what a policy that cannot be trusted comes to.
    pub const STRICT: Self = Self {
        clipboard_managers: false,
        screen_capture: false,
        user_programs: false,
    };

    fn switch(value: &str) -> Result<bool, String> {
        match value {
            "on" => Ok(true),
            "off" => Ok(false),
            other => Err(format!("{other} is not on or off")),
        }
    }

    /// The policy `text` says, or everything that is wrong in it, with the line.
    pub fn parse(text: &str) -> Result<Self, Vec<Problem>> {
        let mut policy = Self::default();
        let mut problems = Vec::new();
        for (at, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let said = match line.len() <= MOST_LINE {
                true => split(line),
                false => Err(format!("a line of more than {MOST_LINE} bytes")),
            };
            let done = said.and_then(|words| match words.as_slice() {
                [name, value] => {
                    let on = Self::switch(value)?;
                    match name.as_str() {
                        "clipboard-managers" => policy.clipboard_managers = on,
                        "screen-capture" => policy.screen_capture = on,
                        "user-programs" => policy.user_programs = on,
                        other => return Err(format!("{other} is not a policy")),
                    }
                    Ok(())
                }
                _ => Err("a line is a name and on or off".to_owned()),
            });
            if let Err(what) = done {
                problems.push(Problem {
                    line: at.saturating_add(1),
                    what,
                });
            }
        }
        match problems.is_empty() {
            true => Ok(policy),
            false => Err(problems),
        }
    }
}

/// Why a file cannot be trusted as a policy, if it cannot.
fn untrusted(file: &File, owner: u32) -> Result<(), String> {
    let meta = file.metadata().map_err(|error| error.to_string())?;
    match () {
        () if !meta.is_file() => Err("it is not a plain file".to_owned()),
        () if meta.uid() != owner => Err("it is not owned by root".to_owned()),
        () if meta.mode() & 0o022 != 0 => Err("others can write it".to_owned()),
        () if meta.len() > MOST_BYTES => Err(format!("it is over {MOST_BYTES} bytes")),
        () => Ok(()),
    }
}

/// The policy in `path`, whose owner must be `owner`. No file is everything on; a file that is
/// not trusted, or has a mistake, is everything off.
pub fn load(path: &Path, owner: u32) -> Policy {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Policy::default(),
        // There, and not to be read (a mode of root's, a folder closed, a policy of SELinux or
        // AppArmor): a policy that cannot be read is no reason to have none (finding A-44 of the
        // audit of 2026-12-29).
        Err(error) => {
            eprintln!(
                "sysdeck-wm: {} cannot be opened: {error}; the strictest policy applies",
                path.display()
            );
            return Policy::STRICT;
        }
    };
    if let Err(why) = untrusted(&file, owner) {
        eprintln!(
            "sysdeck-wm: {}: {why}; the strictest policy applies",
            path.display()
        );
        return Policy::STRICT;
    }
    let mut text = String::new();
    if let Err(error) = (&mut file).take(MOST_BYTES).read_to_string(&mut text) {
        eprintln!(
            "sysdeck-wm: {} was not read: {error}; the strictest policy applies",
            path.display()
        );
        return Policy::STRICT;
    }
    Policy::parse(&text).unwrap_or_else(|problems| {
        for problem in problems {
            eprintln!(
                "sysdeck-wm: {}, line {}: {}; the strictest policy applies",
                path.display(),
                problem.line,
                problem.what
            );
        }
        Policy::STRICT
    })
}

static CURRENT: OnceLock<Policy> = OnceLock::new();

/// Reads the policy of the system, and keeps it for the whole run.
pub fn install() {
    let _ = CURRENT.set(load(Path::new(FILE), ROOT));
}

/// The policy in force: everything on if none was installed.
pub fn current() -> Policy {
    CURRENT.get().copied().unwrap_or_default()
}

#[cfg(test)]
mod tests;
