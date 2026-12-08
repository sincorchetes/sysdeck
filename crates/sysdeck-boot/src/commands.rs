//! The commands that change how the machine boots, for the user to run: sysdeck only writes
//! them in a terminal. Nothing that writes the boot loader can be really sandboxed.

use crate::read::Firmware;

/// Longest the boot menu may be told to wait, in seconds.
pub const MAX_TIMEOUT: u32 = 600;

/// What the user asked to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Default(String),
    /// Forgets the default that was set by hand.
    ClearDefault,
    Timeout(String),
    /// The loader's settings and the kernel parameters.
    Edit,
}

/// Why there is no command for a change; the words are in the catalog under this key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Declarative,
    NotSystemdBoot,
    Entry,
    Timeout,
    NoDefault,
    NoWay,
}

impl Refusal {
    pub fn key(self) -> &'static str {
        match self {
            Refusal::Declarative => "refusal.declarative",
            Refusal::NotSystemdBoot => "refusal.not_systemd_boot",
            Refusal::Entry => "refusal.entry",
            Refusal::Timeout => "refusal.timeout",
            Refusal::NoDefault => "refusal.no_default",
            Refusal::NoWay => "refusal.no_way",
        }
    }
}

/// An id that means nothing to a shell, so it can be written as it is.
fn plain(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+@".contains(c))
}

fn systemd_boot(firmware: &Firmware) -> bool {
    firmware
        .loader
        .as_deref()
        .is_some_and(|l| l.starts_with("systemd-boot"))
}

fn edit(firmware: &Firmware) -> Result<String, Refusal> {
    if systemd_boot(firmware) {
        // Making the file when it is not there would replace every parameter with what is typed.
        return if firmware.cmdline_file {
            Ok("sudoedit /etc/kernel/cmdline && sudo kernel-install add-all".to_owned())
        } else {
            Err(Refusal::NoWay)
        };
    }
    let regenerate = firmware.grub_command.ok_or(Refusal::NoWay)?;
    Ok(format!("sudoedit /etc/default/grub && {regenerate}"))
}

/// The command for a change. A declarative system keeps this in its configuration; only the
/// default set by hand, which would win over it, may be forgotten there.
pub fn command(change: &Change, firmware: &Firmware, declarative: bool) -> Result<String, Refusal> {
    if declarative && *change != Change::ClearDefault {
        return Err(Refusal::Declarative);
    }
    if *change == Change::Edit {
        return edit(firmware);
    }
    if !systemd_boot(firmware) {
        return Err(Refusal::NotSystemdBoot);
    }
    match change {
        Change::Default(id) if plain(id) => Ok(format!("sudo bootctl set-default {id}")),
        Change::Default(_) => Err(Refusal::Entry),
        Change::ClearDefault if firmware.default.is_some() => {
            Ok("sudo bootctl set-default \"\"".to_owned())
        }
        Change::ClearDefault => Err(Refusal::NoDefault),
        Change::Timeout(text) => text
            .parse::<u32>()
            .ok()
            .filter(|seconds| *seconds <= MAX_TIMEOUT)
            .map(|seconds| format!("sudo bootctl set-timeout {seconds}"))
            .ok_or(Refusal::Timeout),
        Change::Edit => edit(firmware),
    }
}

#[cfg(test)]
mod tests;
