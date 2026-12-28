//! What the command line of the binary may say: three words, one of them with a word after it, and
//! nothing else.

use std::ffi::OsString;

use sysdeck_libvirt::DomainUuid;

/// What the unit is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Serve the connection that systemd accepted (`Accept=yes`, on the standard input), after
    /// reading in the configuration of libvirt that it asks polkit about each call (`asked`).
    Serve,
    /// The same, where whoever wrote the unit says that libvirt asks polkit and its configuration
    /// is not where it can be read: NixOS, whose libvirt is started with a file of the store, and
    /// whose module does not build a system that freezes guests without that line.
    ServeVouched,
    /// Thaw what a run that is dead left frozen.
    Sweep,
    /// Print the pin of the disks of a machine, for the profile.
    Pin(DomainUuid),
}

/// The text that says how it is used.
pub const USAGE: &str =
    "usage: sysdeck-backup-guest-run serve [libvirt-asks-polkit] | sweep | pin <uuid>";

/// The word after `serve` that says so.
pub const VOUCHED: &str = "libvirt-asks-polkit";

/// The arguments after the name of the program. A word that is not text, a word that is not one of
/// the three, a missing uuid and anything after it are all the same answer: the usage.
pub fn parse(args: &[OsString]) -> Result<Action, &'static str> {
    let words: Option<Vec<&str>> = args.iter().map(|arg| arg.to_str()).collect();
    match words.as_deref() {
        Some(["serve"]) => Ok(Action::Serve),
        Some(["serve", VOUCHED]) => Ok(Action::ServeVouched),
        Some(["sweep"]) => Ok(Action::Sweep),
        Some(["pin", uuid]) => DomainUuid::parse(uuid).map(Action::Pin).map_err(|_| USAGE),
        _ => Err(USAGE),
    }
}

#[cfg(test)]
mod tests;
