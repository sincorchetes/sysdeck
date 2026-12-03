use std::{fs, path::PathBuf};

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-sysinfo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn put(&self, path: &str, text: &str) {
        let full = self.0.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }

    /// A machine as a modern NixOS laptop with a few weaknesses.
    fn machine(name: &str) -> Self {
        let tree = Self::new(name);
        tree.put(
            "etc/os-release",
            "NAME=NixOS\nID=nixos\nVERSION_ID=\"26.05\"\nPRETTY_NAME=\"NixOS 26.05 (Yarara)\"\nBUILD_ID=\"26.05.1\"\n",
        );
        tree.put("proc/sys/kernel/osrelease", "6.18.63\n");
        tree.put(
            "proc/cpuinfo",
            "processor\t: 0\nvendor_id\t: AuthenticAMD\nmodel name\t: AMD Ryzen 7 7840U\n\nprocessor\t: 1\nvendor_id\t: AuthenticAMD\nmodel name\t: AMD Ryzen 7 7840U\n",
        );
        tree.put(
            "proc/cmdline",
            "BOOT_IMAGE=/kernel init=/nix/store/x/init quiet\n",
        );
        tree.put("sys/devices/system/cpu/smt/active", "1\n");
        let v = "sys/devices/system/cpu/vulnerabilities";
        tree.put(
            &format!("{v}/spectre_v2"),
            "Mitigation: Retpolines; IBPB: conditional\n",
        );
        tree.put(&format!("{v}/meltdown"), "Not affected\n");
        tree.put(
            &format!("{v}/mmio_stale_data"),
            "Vulnerable: Clear CPU buffers attempted, no microcode\n",
        );
        tree
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_machine_is_read_from_the_files_of_the_kernel() {
    let tree = Tree::machine("full");
    let info = read(&tree.0, None);
    assert_eq!(info.os.name, "NixOS 26.05 (Yarara)");
    assert_eq!(info.os.id, "nixos");
    assert_eq!(info.os.version, "26.05");
    assert_eq!(info.kernel, "6.18.63");
    assert_eq!(info.cpu.model, "AMD Ryzen 7 7840U");
    assert_eq!(info.cpu.vendor, "AuthenticAMD");
    assert_eq!(info.cpu.threads, 2);
    assert_eq!(info.smt, Some(true));
    assert_eq!(info.mitigations_arg, None);
}

#[test]
fn the_weaknesses_come_sorted_each_with_its_state_and_what_the_kernel_said() {
    let tree = Tree::machine("vulns");
    let info = read(&tree.0, None);
    let names: Vec<_> = info
        .vulnerabilities
        .iter()
        .map(|v| v.name.as_str())
        .collect();
    assert_eq!(names, ["meltdown", "mmio_stale_data", "spectre_v2"]);
    assert_eq!(info.vulnerabilities[0].status, Status::NotAffected);
    assert_eq!(info.vulnerabilities[1].status, Status::Vulnerable);
    assert_eq!(info.vulnerabilities[2].status, Status::Mitigated);
    assert!(info.vulnerabilities[2].detail.contains("Retpolines"));
}

#[test]
fn what_is_not_a_plain_name_or_has_no_text_is_left_out() {
    let tree = Tree::machine("odd");
    let v = "sys/devices/system/cpu/vulnerabilities";
    tree.put(&format!("{v}/Bad-Name"), "Not affected\n");
    tree.put(&format!("{v}/empty"), "\n");
    tree.put(&format!("{v}/{}", "x".repeat(60)), "Not affected\n");
    fs::create_dir_all(tree.0.join(format!("{v}/a_folder"))).unwrap();
    assert_eq!(read(&tree.0, None).vulnerabilities.len(), 3);
}

#[test]
fn only_so_many_weaknesses_are_listed() {
    let tree = Tree::new("many");
    for n in 0..200 {
        tree.put(
            &format!("sys/devices/system/cpu/vulnerabilities/v{n:03}"),
            "Not affected\n",
        );
    }
    assert_eq!(
        read(&tree.0, None).vulnerabilities.len(),
        MAX_VULNERABILITIES
    );
}

#[test]
fn a_hostile_text_is_cleaned_and_cut() {
    let tree = Tree::new("hostile");
    tree.put(
        "etc/os-release",
        &format!(
            "PRETTY_NAME=\"Evil\u{1b}[2J{}\"\nID=Ev!l/../\n",
            "x".repeat(500)
        ),
    );
    tree.put("proc/cpuinfo", "model name\t: CPU\u{7}\n");
    let info = read(&tree.0, None);
    assert!(!info.os.name.contains('\u{1b}'));
    assert_eq!(info.os.name.chars().count(), crate::model::MAX_TEXT);
    assert_eq!(
        info.os.id, "evl",
        "only letters, digits, - and _ stay, and the case goes down"
    );
    assert_eq!(info.cpu.model, "CPU?");
}

#[test]
fn the_os_release_of_usr_lib_is_used_when_etc_has_none_and_a_machine_without_files_is_empty() {
    let tree = Tree::new("usrlib");
    tree.put("usr/lib/os-release", "NAME='Debian GNU/Linux'\nID=debian\n");
    let info = read(&tree.0, None);
    assert_eq!(info.os.name, "Debian GNU/Linux");
    assert_eq!(info.os.id, "debian");
    let nothing = read(&tree.0.join("nowhere"), None);
    assert_eq!(nothing, Info::default());
}

#[test]
fn the_mitigations_of_the_command_line_are_told_and_a_strange_value_is_not() {
    let tree = Tree::new("cmdline");
    tree.put("proc/cmdline", "quiet mitigations=off splash\n");
    assert_eq!(read(&tree.0, None).mitigations_arg.as_deref(), Some("off"));
    tree.put("proc/cmdline", "mitigations=auto,nosmt\n");
    assert_eq!(
        read(&tree.0, None).mitigations_arg.as_deref(),
        Some("auto,nosmt")
    );
    tree.put("proc/cmdline", "mitigations=$(rm)\n");
    assert_eq!(read(&tree.0, None).mitigations_arg, None);
}

#[test]
fn a_file_that_is_not_regular_is_not_read() {
    let tree = Tree::new("notfile");
    fs::create_dir_all(tree.0.join("proc/sys/kernel/osrelease")).unwrap();
    assert_eq!(read(&tree.0, None).kernel, "");
}

#[test]
fn smt_is_told_only_when_the_kernel_says_one_or_zero() {
    let tree = Tree::new("smt");
    tree.put("sys/devices/system/cpu/smt/active", "0\n");
    assert_eq!(read(&tree.0, None).smt, Some(false));
    tree.put("sys/devices/system/cpu/smt/active", "maybe\n");
    assert_eq!(read(&tree.0, None).smt, None);
}
