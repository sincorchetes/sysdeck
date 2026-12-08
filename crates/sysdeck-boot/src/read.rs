//! What the firmware and the boot loader left to be read, under a root so tests use their own.
//! All of it is world-readable; nothing is written. The values are untrusted.

use std::{fs::File, io::Read, path::Path};

use crate::{
    efi::{self, GLOBAL, Keys, LOADER, Menu, clean},
    grub,
};

const MAX_CMDLINE: u64 = 4096;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SecureBoot {
    #[default]
    Unknown,
    Enabled,
    Disabled,
    /// The firmware takes new keys without checking who they come from.
    SetupMode,
}

/// How this system changes the parameters of its kernels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Parameters {
    #[default]
    Unknown,
    /// Fedora and its family.
    Grubby,
    /// `/etc/default/grub`, then this command makes GRUB's configuration again.
    GrubDefault(&'static str),
    /// `/etc/kernel/cmdline`, which systemd's `kernel-install` reads.
    CmdlineFile,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Firmware {
    pub uefi: bool,
    pub secure_boot: SecureBoot,
    /// The name the loader gives itself, or "GRUB" when only its files tell.
    pub loader: Option<String>,
    /// The entry that was started, and the one the loader starts by default.
    pub booted: Option<String>,
    pub default: Option<String>,
    pub parameters: Vec<String>,
    pub tool: Parameters,
    /// How GRUB's configuration is made again here, if it can be told.
    pub grub_command: Option<&'static str>,
    /// Whether GRUB's commands are named `grub2-`.
    pub grub2: bool,
    pub grub_entries: Vec<String>,
    pub menu: Menu,
    pub keys: Keys,
    pub sbctl: bool,
    pub mokutil: bool,
}

/// Where programs are, on the usual distributions and on NixOS.
const PROGRAMS: [&str; 3] = ["usr/sbin", "usr/bin", "run/current-system/sw/bin"];

fn installed(root: &Path, program: &str) -> bool {
    PROGRAMS
        .iter()
        .any(|dir| root.join(dir).join(program).exists())
}

fn text(root: &Path, name: &str) -> Option<String> {
    let value = efi::variable(root, name, LOADER)?;
    Some(efi::utf16(&value)).filter(|t| !t.is_empty())
}

fn secure_boot(root: &Path) -> SecureBoot {
    let flag = |name| efi::variable(root, name, GLOBAL)?.first().copied();
    match (flag("SecureBoot"), flag("SetupMode")) {
        (_, Some(1)) => SecureBoot::SetupMode,
        (Some(1), _) => SecureBoot::Enabled,
        (Some(0), _) => SecureBoot::Disabled,
        _ => SecureBoot::Unknown,
    }
}

fn loader(root: &Path) -> Option<String> {
    let grub = || {
        ["boot/grub", "boot/grub2"]
            .iter()
            .any(|dir| root.join(dir).is_dir())
            .then(|| "GRUB".to_owned())
    };
    text(root, "LoaderInfo").or_else(grub)
}

fn parameters(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let read = File::open(root.join("proc/cmdline"))
        .and_then(|file| file.take(MAX_CMDLINE).read_to_end(&mut found));
    if read.is_err() {
        return vec![];
    }
    String::from_utf8_lossy(&found)
        .split_whitespace()
        .map(|word| clean(word.chars()))
        .take(64)
        .collect()
}

/// Debian has a script for it; the others name the command after their folder.
fn grub_command(root: &Path) -> Option<&'static str> {
    if installed(root, "update-grub") {
        Some("sudo update-grub")
    } else if root.join("boot/grub2").is_dir() {
        Some("sudo grub2-mkconfig -o /boot/grub2/grub.cfg")
    } else if root.join("boot/grub").is_dir() {
        Some("sudo grub-mkconfig -o /boot/grub/grub.cfg")
    } else {
        None
    }
}

fn tool(root: &Path, loader: Option<&str>) -> Parameters {
    if installed(root, "grubby") {
        return Parameters::Grubby;
    }
    if loader.is_some_and(|l| l.starts_with("systemd-boot")) {
        // Making the file when it is not there would replace every parameter.
        return if root.join("etc/kernel/cmdline").is_file() {
            Parameters::CmdlineFile
        } else {
            Parameters::Unknown
        };
    }
    match grub_command(root) {
        Some(command) => Parameters::GrubDefault(command),
        None => Parameters::Unknown,
    }
}

pub fn firmware(root: &Path) -> Firmware {
    let loader = loader(root);
    Firmware {
        uefi: root.join("sys/firmware/efi").is_dir(),
        secure_boot: secure_boot(root),
        booted: text(root, "LoaderEntrySelected"),
        default: text(root, "LoaderEntryDefault"),
        parameters: parameters(root),
        tool: tool(root, loader.as_deref()),
        grub_command: grub_command(root),
        grub2: root.join("boot/grub2").is_dir(),
        grub_entries: grub::entries(root),
        menu: efi::menu(root),
        keys: efi::keys(root),
        sbctl: installed(root, "sbctl"),
        mokutil: installed(root, "mokutil"),
        loader,
    }
}

#[cfg(test)]
mod tests;
