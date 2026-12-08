use std::fs;

use super::*;
use crate::efi::tests::{root, set, wide};

fn touch(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn a_uefi_machine_with_systemd_boot_is_read() {
    let root = root("uefi");
    set(&root, "SecureBoot", GLOBAL, &[1]);
    set(&root, "SetupMode", GLOBAL, &[0]);
    set(&root, "LoaderInfo", LOADER, &wide("systemd-boot 260\u{1b}"));
    set(&root, "LoaderEntrySelected", LOADER, &wide("nixos-2.conf"));
    touch(&root, "proc/cmdline", "quiet splash\n");
    let got = firmware(&root);
    assert!(got.uefi);
    assert_eq!(got.secure_boot, SecureBoot::Enabled);
    assert_eq!(got.loader.as_deref(), Some("systemd-boot 260"));
    assert_eq!(got.booted.as_deref(), Some("nixos-2.conf"));
    assert_eq!(got.default, None);
    assert_eq!(got.parameters, ["quiet", "splash"]);
    assert_eq!(got.tool, Parameters::Unknown);
    touch(&root, "etc/kernel/cmdline", "quiet\n");
    assert_eq!(firmware(&root).tool, Parameters::CmdlineFile);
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
fn without_efi_the_files_of_grub_name_the_loader_and_its_commands() {
    let root = root("bios");
    fs::remove_dir_all(root.join("sys")).unwrap();
    touch(&root, "boot/grub2/grub.cfg", "menuentry 'Alma' {\n}\n");
    let got = firmware(&root);
    assert!(!got.uefi && got.grub2);
    assert_eq!(got.loader.as_deref(), Some("GRUB"));
    assert_eq!(got.grub_entries, ["Alma"]);
    assert!(matches!(got.tool, Parameters::GrubDefault(c) if c.contains("grub2-mkconfig")));
    touch(&root, "usr/sbin/grubby", "");
    touch(&root, "usr/sbin/update-grub", "");
    let got = firmware(&root);
    assert_eq!(got.tool, Parameters::Grubby);
    assert_eq!(got.grub_command, Some("sudo update-grub"));
}

/// Run by hand to check what a real machine says: it only reads.
#[test]
#[ignore = "reads this machine"]
fn this_machine_is_read() {
    let mut got = firmware(Path::new("/"));
    got.parameters.truncate(3);
    println!("{got:#?}");
}
