//! What the firmware and the boot loader left to be read, under a root so tests use their own.
//! All of it is world-readable; nothing is written. The values are untrusted.

use std::{fs::File, io::Read, path::Path};

const EFIVARS: &str = "sys/firmware/efi/efivars";
/// The namespaces of the firmware's own variables and of the Boot Loader Interface.
const GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
const LOADER: &str = "4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";
const MAX_VARIABLE: u64 = 1024;
const MAX_TEXT: usize = 200;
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
    /// How GRUB's configuration is made again here, if it can be told.
    pub grub_command: Option<&'static str>,
    /// Whether the kernel parameters of new entries are kept in `/etc/kernel/cmdline`.
    pub cmdline_file: bool,
}

fn bytes(path: &Path, max: u64) -> Option<Vec<u8>> {
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut found = Vec::new();
    File::open(path)
        .ok()?
        .take(max)
        .read_to_end(&mut found)
        .ok()?;
    Some(found)
}

/// The value of an EFI variable: what follows its four bytes of attributes.
fn variable(root: &Path, name: &str, space: &str) -> Option<Vec<u8>> {
    let path = root.join(EFIVARS).join(format!("{name}-{space}"));
    bytes(&path, MAX_VARIABLE).and_then(|b| b.get(4..).map(<[u8]>::to_vec))
}

fn clean(text: impl Iterator<Item = char>) -> String {
    text.filter(|c| !c.is_control()).take(MAX_TEXT).collect()
}

/// A variable that holds UTF-16 text ending in a zero.
fn text(root: &Path, name: &str) -> Option<String> {
    let value = variable(root, name, LOADER)?;
    let units = value
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0);
    let decoded = char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER));
    Some(clean(decoded)).filter(|t| !t.is_empty())
}

fn secure_boot(root: &Path) -> SecureBoot {
    let flag = |name| variable(root, name, GLOBAL)?.first().copied();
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
    let found = bytes(&root.join("proc/cmdline"), MAX_CMDLINE).unwrap_or_default();
    let line = String::from_utf8_lossy(&found);
    line.split_whitespace()
        .map(|word| clean(word.chars()))
        .take(64)
        .collect()
}

/// Debian has a script for it; the others name the command after their folder.
fn grub_command(root: &Path) -> Option<&'static str> {
    if root.join("usr/sbin/update-grub").is_file() {
        Some("sudo update-grub")
    } else if root.join("boot/grub2").is_dir() {
        Some("sudo grub2-mkconfig -o /boot/grub2/grub.cfg")
    } else if root.join("boot/grub").is_dir() {
        Some("sudo grub-mkconfig -o /boot/grub/grub.cfg")
    } else {
        None
    }
}

pub fn firmware(root: &Path) -> Firmware {
    Firmware {
        uefi: root.join("sys/firmware/efi").is_dir(),
        secure_boot: secure_boot(root),
        loader: loader(root),
        booted: text(root, "LoaderEntrySelected"),
        default: text(root, "LoaderEntryDefault"),
        parameters: parameters(root),
        grub_command: grub_command(root),
        cmdline_file: root.join("etc/kernel/cmdline").is_file(),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::*;

    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("sysdeck-boot-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(EFIVARS)).unwrap();
        fs::create_dir_all(root.join("proc")).unwrap();
        root
    }

    fn set(root: &Path, name: &str, space: &str, value: &[u8]) {
        let content = [&[6, 0, 0, 0][..], value].concat();
        fs::write(root.join(EFIVARS).join(format!("{name}-{space}")), content).unwrap();
    }

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    #[test]
    fn a_uefi_machine_with_systemd_boot_is_read() {
        let root = root("uefi");
        set(&root, "SecureBoot", GLOBAL, &[1]);
        set(&root, "SetupMode", GLOBAL, &[0]);
        set(
            &root,
            "LoaderInfo",
            LOADER,
            &utf16("systemd-boot 260\u{1b}"),
        );
        set(&root, "LoaderEntrySelected", LOADER, &utf16("nixos-2.conf"));
        fs::write(root.join("proc/cmdline"), "quiet splash\n").unwrap();
        let got = firmware(&root);
        assert!(got.uefi);
        assert_eq!(got.secure_boot, SecureBoot::Enabled);
        assert_eq!(got.loader.as_deref(), Some("systemd-boot 260"));
        assert_eq!(got.booted.as_deref(), Some("nixos-2.conf"));
        assert_eq!(got.default, None);
        assert_eq!(got.parameters, ["quiet", "splash"]);
    }

    #[test]
    fn secure_boot_off_in_setup_mode_or_unsaid_are_told_apart() {
        let root = root("secure");
        assert_eq!(secure_boot(&root), SecureBoot::Unknown);
        set(&root, "SecureBoot", GLOBAL, &[0]);
        assert_eq!(secure_boot(&root), SecureBoot::Disabled);
        set(&root, "SetupMode", GLOBAL, &[1]);
        assert_eq!(secure_boot(&root), SecureBoot::SetupMode);
    }

    #[test]
    fn without_efi_only_the_files_of_grub_name_the_loader() {
        let root = root("bios");
        fs::remove_dir_all(root.join("sys")).unwrap();
        fs::create_dir_all(root.join("boot/grub2")).unwrap();
        let got = firmware(&root);
        assert!(!got.uefi);
        assert_eq!(got.loader.as_deref(), Some("GRUB"));
        assert!(got.grub_command.unwrap().contains("grub2-mkconfig"));
        assert!(!got.cmdline_file);
    }

    /// Run by hand to check what a real machine says: it only reads.
    #[test]
    #[ignore = "reads this machine"]
    fn this_machine_is_read() {
        let mut got = firmware(Path::new("/"));
        got.parameters.truncate(3);
        println!("{got:#?}");
    }
}
