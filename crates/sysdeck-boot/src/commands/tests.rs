use std::{fs, process};

use super::*;
use crate::{
    efi::{Entry, Menu},
    read::{Parameters, SecureBoot},
};

fn systemd() -> Firmware {
    Firmware {
        loader: Some("systemd-boot 262".into()),
        default: Some("old.conf".into()),
        tool: Parameters::CmdlineFile,
        ..Firmware::default()
    }
}

fn grub() -> Firmware {
    Firmware {
        loader: Some("GRUB".into()),
        grub_command: Some("sudo update-grub"),
        tool: Parameters::GrubDefault("sudo update-grub"),
        ..Firmware::default()
    }
}

fn line(change: Change, firmware: &Firmware) -> Result<String, Refusal> {
    command(&change, firmware, false).map(|c| c.line)
}

#[test]
fn systemd_boot_is_changed_with_bootctl() {
    let firmware = systemd();
    let default = Change::Default("nixos-1.conf".into());
    assert_eq!(
        line(default, &firmware).unwrap(),
        "sudo bootctl set-default nixos-1.conf"
    );
    assert_eq!(
        line(Change::ClearDefault, &firmware).unwrap(),
        "sudo bootctl set-default \"\""
    );
    assert_eq!(
        line(Change::Timeout("5".into()), &firmware).unwrap(),
        "sudo bootctl set-timeout 5"
    );
    assert!(
        line(Change::Edit, &firmware)
            .unwrap()
            .contains("kernel-install")
    );
}

#[test]
fn nothing_that_a_shell_would_read_is_written() {
    let mut firmware = systemd();
    firmware.sbctl = true;
    for odd in [
        "", "a b", "x;reboot", "$(x)", "a'b", "-h", "a\nb", "`x`", "a|b",
    ] {
        let changes = [
            Change::Default(odd.into()),
            Change::Timeout(odd.into()),
            Change::AddParameter(odd.into()),
            Change::RemoveParameter(odd.into()),
            Change::Sign(format!("/{odd}x y")),
        ];
        for change in changes {
            assert!(line(change.clone(), &firmware).is_err(), "{change:?}");
        }
    }
    for file in ["relative", "/boot/../etc/x"] {
        let got = line(Change::Sign(file.into()), &firmware);
        assert_eq!(got, Err(Refusal::Path), "{file}");
    }
    let got = line(Change::GrubOnce("a'; reboot; '".into()), &grub());
    assert_eq!(got, Err(Refusal::Entry));
}

#[test]
fn grub_entries_are_chosen_by_title_and_grub_has_no_bootctl() {
    let title = Change::GrubOnce("Advanced>Linux 6.12".into());
    assert_eq!(
        line(title, &grub()).unwrap(),
        "sudo grub-reboot 'Advanced>Linux 6.12'"
    );
    let two = Firmware {
        grub2: true,
        ..grub()
    };
    assert!(
        line(Change::GrubDefault("Alma".into()), &two)
            .unwrap()
            .starts_with("sudo grub2-set-default")
    );
    assert_eq!(
        line(Change::Timeout("5".into()), &grub()),
        Err(Refusal::NotSystemdBoot)
    );
    assert_eq!(
        line(Change::GrubOnce("x".into()), &systemd()),
        Err(Refusal::NotGrub)
    );
}

#[test]
fn firmware_entries_are_changed_by_number_with_care() {
    let entry = |number| Entry {
        number,
        title: "x".into(),
        active: true,
    };
    let firmware = Firmware {
        menu: Menu {
            entries: vec![entry(0), entry(0x1A)],
            current: Some(0),
            ..Menu::default()
        },
        ..Firmware::default()
    };
    let of = |change| line(change, &firmware);
    assert_eq!(of(Change::EfiNext(26)).unwrap(), "sudo efibootmgr -n 001A");
    assert_eq!(
        of(Change::EfiOrder(vec![26, 0])).unwrap(),
        "sudo efibootmgr -o 001A,0000"
    );
    assert_eq!(
        of(Change::EfiActive(26, false)).unwrap(),
        "sudo efibootmgr -b 001A -A"
    );
    assert_eq!(
        of(Change::EfiDelete(26, "001a".into())).unwrap(),
        "sudo efibootmgr -b 001A -B"
    );
    assert_eq!(
        of(Change::EfiDelete(26, "1".into())),
        Err(Refusal::Mistyped)
    );
    assert_eq!(
        of(Change::EfiDelete(0, "0000".into())),
        Err(Refusal::Current)
    );
    assert_eq!(of(Change::EfiNext(5)), Err(Refusal::Entry));
    assert_eq!(of(Change::EfiClearNext), Err(Refusal::NoNext));
}

#[test]
fn keys_are_enrolled_only_in_setup_mode_and_keeping_microsofts() {
    let mut firmware = systemd();
    assert_eq!(line(Change::CreateKeys, &firmware), Err(Refusal::NoSbctl));
    firmware.sbctl = true;
    assert_eq!(
        line(Change::EnrollKeys, &firmware),
        Err(Refusal::NotSetupMode)
    );
    firmware.secure_boot = SecureBoot::SetupMode;
    assert_eq!(
        line(Change::EnrollKeys, &firmware).unwrap(),
        "sudo sbctl enroll-keys --microsoft"
    );
    assert_eq!(
        line(Change::OwnerKey("/root/mok.der".into()), &firmware),
        Err(Refusal::NoMokutil)
    );
}

#[test]
fn the_parameters_that_find_the_system_are_never_removed() {
    for word in ["root=/dev/sda1", "init=/x", "initrd=a"] {
        let got = line(Change::RemoveParameter(word.into()), &grub());
        assert_eq!(got, Err(Refusal::Essential), "{word}");
    }
    let unknown = Firmware::default();
    assert_eq!(
        line(Change::AddParameter("quiet".into()), &unknown),
        Err(Refusal::NoWay)
    );
}

#[test]
fn a_declarative_system_keeps_its_loader_in_the_configuration() {
    for change in [
        Change::Default("a.conf".into()),
        Change::Timeout("5".into()),
        Change::Edit,
        Change::AddParameter("quiet".into()),
        Change::Sign("/boot/x.efi".into()),
    ] {
        let got = command(&change, &systemd(), true);
        assert_eq!(got, Err(Refusal::Declarative), "{change:?}");
    }
    assert!(command(&Change::ClearDefault, &systemd(), true).is_ok());
}

/// What the written `sed` does to a file, run with the real `sed`.
fn edited(change: Change, firmware: &Firmware, content: &str, name: &str) -> String {
    let command = line(change, firmware).unwrap();
    let script = command.split('\'').nth(1).expect("a quoted script");
    let file = std::env::temp_dir().join(format!("sysdeck-sed-{name}-{}", process::id()));
    fs::write(&file, content).unwrap();
    let done = process::Command::new("sed")
        .args(["-i", "-E", script])
        .arg(&file)
        .status()
        .unwrap();
    assert!(done.success(), "{script}");
    fs::read_to_string(file).unwrap()
}

#[test]
fn the_edits_of_grubs_file_change_only_the_parameter() {
    let file = "GRUB_TIMEOUT=5\nGRUB_CMDLINE_LINUX_DEFAULT=\"quiet splash\"\n\
                GRUB_CMDLINE_LINUX=\"console=tty0\"\n";
    let added = edited(
        Change::AddParameter("iommu=pt".into()),
        &grub(),
        file,
        "add",
    );
    assert_eq!(
        added,
        file.replace("console=tty0\"", "console=tty0 iommu=pt\"")
    );
    let removed = edited(
        Change::RemoveParameter("splash".into()),
        &grub(),
        file,
        "remove",
    );
    assert_eq!(removed, file.replace("quiet splash\"", "quiet \""));
    let other = edited(
        Change::RemoveParameter("spl.sh".into()),
        &grub(),
        file,
        "dot",
    );
    assert_eq!(other, file, "a dot only matches a dot");
}

#[test]
fn the_edits_of_the_parameters_file_change_only_the_parameter() {
    let file = "root=/dev/sda2 quiet mitigations=off rw\n";
    let removed = edited(
        Change::RemoveParameter("mitigations=off".into()),
        &systemd(),
        file,
        "cmdline-remove",
    );
    assert_eq!(removed, "root=/dev/sda2 quiet  rw\n");
    let added = edited(
        Change::AddParameter("nowatchdog".into()),
        &systemd(),
        file,
        "cmdline-add",
    );
    assert_eq!(
        added,
        "root=/dev/sda2 quiet mitigations=off rw nowatchdog\n"
    );
}
