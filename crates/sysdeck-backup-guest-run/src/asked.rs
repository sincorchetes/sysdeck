//! Whether libvirt asks polkit about each thing that is done to a machine.
//!
//! The unit is let in by a rule of polkit: `org.libvirt.unix.manage` to connect for writing, and
//! the freeze of the machines of its profile. That is all it can do **only if libvirt asks polkit
//! about the rest**, which it does when its configuration says `access_drivers = [ "polkit" ]`.
//! Without that line the access driver is `none`: whoever connects for writing may do anything to
//! any machine and to the host through one (a disk that is `/dev/sda`), and a unit "with no
//! capability" is as good as root. So the unit serves nothing until the line is there.
//!
//! What is read is the file of the daemon behind the socket, which is `libvirtd.conf` with one
//! daemon and `virtqemud.conf` with the split ones. Which of the two runs is not looked into:
//! **every one of the two that exists must say it**, and one at least must exist. A file that
//! cannot be read, that is too big or that says it in a way this does not read (a list over
//! several lines) is a no. It is what the file says, not what the daemon that runs was started
//! with: a daemon that was not started again after the line was written is not seen here.

use std::{
    fs::File,
    io::{ErrorKind, Read},
    path::Path,
};

/// Where libvirt keeps its configuration.
pub const LIBVIRT_CONFIG: &str = "/etc/libvirt";
/// The daemons whose file counts: the one daemon, and the one of QEMU of the split ones.
pub const LIBVIRT_FILES: [&str; 2] = ["libvirtd.conf", "virtqemud.conf"];
/// The most that is read of a file. The ones of libvirt are some 20 KiB of comments.
const MOST: u64 = 256 * 1024;
const KEY: &str = "access_drivers";
const DRIVER: &str = "polkit";

/// Why the unit cannot tell that libvirt asks polkit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotAsked {
    /// Neither file is there.
    NoFile,
    /// A file is there and cannot be read, or is too big.
    Unreadable(&'static str),
    /// A file is there and does not say that the driver is polkit.
    NotSaid(&'static str),
}

impl std::fmt::Display for NotAsked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoFile => f.write_str("no libvirtd.conf and no virtqemud.conf"),
            Self::Unreadable(file) => write!(f, "{file} cannot be read"),
            Self::NotSaid(file) => {
                write!(f, "{file} does not say access_drivers = [ \"polkit\" ]")
            }
        }
    }
}

/// Whether every file of libvirt under `folder` says that polkit is asked.
pub fn libvirt_asks_polkit(folder: &Path) -> Result<(), NotAsked> {
    let mut found = false;
    for name in LIBVIRT_FILES {
        let Some(text) = read(&folder.join(name), name)? else {
            continue;
        };
        if !says_polkit(&text) {
            return Err(NotAsked::NotSaid(name));
        }
        found = true;
    }
    if found { Ok(()) } else { Err(NotAsked::NoFile) }
}

/// The text of a file, nothing if it is not there, and an error for anything else.
fn read(path: &Path, name: &'static str) -> Result<Option<String>, NotAsked> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(NotAsked::Unreadable(name)),
    };
    let mut text = String::new();
    let read = file.take(MOST + 1).read_to_string(&mut text);
    match read {
        Ok(len) if len as u64 <= MOST => Ok(Some(text)),
        _ => Err(NotAsked::Unreadable(name)),
    }
}

/// Whether the last line that sets the access drivers names polkit among them. libvirt asks
/// every driver of the list, so polkit with another one is still asked.
fn says_polkit(text: &str) -> bool {
    text.lines()
        .filter_map(|line| line.trim().split_once('='))
        .rfind(|(key, _)| key.trim() == KEY)
        .is_some_and(|(_, value)| drivers(value).is_some_and(|list| list.contains(&DRIVER)))
}

/// The names of a list written on one line, `[ "a", "b" ]`, with nothing after it but a comment.
fn drivers(value: &str) -> Option<Vec<&str>> {
    let value = value.split('#').next()?.trim();
    let inside = value.strip_prefix('[')?.strip_suffix(']')?;
    inside
        .split(',')
        .map(|item| item.trim().strip_prefix('"')?.strip_suffix('"'))
        .collect()
}

#[cfg(test)]
#[path = "asked_tests.rs"]
mod tests;
