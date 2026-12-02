use std::{fs, os::unix::fs::symlink};

use super::*;

fn machine(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sysdeck-gpud-hw-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bus/pci/devices/0000:03:00.0")).unwrap();
    fs::write(
        root.join("bus/pci/devices/0000:03:00.0/class"),
        "0x030000\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("devices/pci0000:00/0000:03:00.0")).unwrap();
    let chip = root.join("class/hwmon/hwmon7");
    fs::create_dir_all(&chip).unwrap();
    symlink(
        "../../../devices/pci0000:00/0000:03:00.0",
        chip.join("device"),
    )
    .unwrap();
    for (file, watts) in [
        ("power1_cap", 200),
        ("power1_cap_min", 100),
        ("power1_cap_max", 250),
        ("power1_cap_default", 220),
    ] {
        fs::write(chip.join(file), format!("{}\n", watts * 1_000_000)).unwrap();
    }
    root
}

#[test]
fn a_limit_is_written_in_microwatts_over_the_old_one() {
    let root = machine("write");
    let kernel = Kernel::at(root.clone());
    kernel.write("0000:03:00.0", 120).unwrap();
    let written = fs::read_to_string(root.join("class/hwmon/hwmon7/power1_cap")).unwrap();
    assert_eq!(written, "120000000");
    assert_eq!(kernel.card("0000:03:00.0").unwrap().current, Some(120));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_card_that_is_not_there_or_a_file_that_cannot_be_written_is_told() {
    let root = machine("told");
    let kernel = Kernel::at(root.clone());
    assert!(kernel.card("0000:09:00.0").is_none());
    assert!(
        kernel
            .write("0000:09:00.0", 120)
            .unwrap_err()
            .contains("not there")
    );
    // Never created: without the file the card is not offered at all.
    fs::remove_file(root.join("class/hwmon/hwmon7/power1_cap")).unwrap();
    assert!(kernel.write("0000:03:00.0", 120).is_err());
    let _ = fs::remove_dir_all(root);
}
