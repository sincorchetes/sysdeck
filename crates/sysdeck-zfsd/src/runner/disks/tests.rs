use std::fs;

use super::*;

/// A sysfs with the disks `sda` (partitions `sda1`, `sda2`) and `sdb`, and `sda1` a partition.
fn sysfs(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("sysdeck-zfsd-disks-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for part in ["sda/sda1", "sda/sda2"] {
        fs::create_dir_all(root.join(part)).unwrap();
        fs::write(root.join(part).join("partition"), "1").unwrap();
    }
    fs::create_dir_all(root.join("sda1/holders")).unwrap();
    fs::write(root.join("sda1/partition"), "1").unwrap();
    fs::create_dir_all(root.join("sdb/holders")).unwrap();
    root
}

#[test]
fn a_whole_disk_nothing_uses_is_free() {
    let root = sysfs("free");
    assert_eq!(free_named(&root, "", "sdb", "/dev/sdb"), Ok(()));
    assert_eq!(
        free_named(&root, "/dev/sdc1 / ext4", "sdb", "/dev/sdb"),
        Ok(())
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_partition_or_what_is_not_there_is_not_a_whole_disk() {
    let root = sysfs("whole");
    for name in ["sda1", "nope"] {
        let said = free_named(&root, "", name, "/dev/x").unwrap_err();
        assert!(said.contains("not a whole disk"), "{name}: {said}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_mount_of_the_disk_or_of_a_partition_makes_it_busy() {
    let root = sysfs("mounts");
    for in_use in [
        "/dev/sdb /mnt ext4 rw 0 0",
        "/dev/sda1 /boot vfat rw 0 0",
        "x\n/dev/sda2 none swap sw 0 0",
    ] {
        let disk = if in_use.contains("sdb") { "sdb" } else { "sda" };
        assert!(
            free_named(&root, in_use, disk, "/dev/x")
                .unwrap_err()
                .contains("in use"),
            "{in_use}"
        );
    }
    assert_eq!(
        free_named(&root, "/dev/sdb1 /mnt ext4", "sdb", "/dev/sdb"),
        Ok(()),
        "another disk's partition"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_holder_of_the_disk_or_of_a_partition_makes_it_busy() {
    let root = sysfs("holders");
    fs::create_dir_all(root.join("sdb/holders/dm-0")).unwrap();
    assert!(
        free_named(&root, "", "sdb", "/dev/sdb")
            .unwrap_err()
            .contains("in use")
    );
    fs::create_dir_all(root.join("sda1/holders/md0")).unwrap();
    assert!(
        free_named(&root, "", "sda", "/dev/sda")
            .unwrap_err()
            .contains("in use")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn only_a_block_device_directly_under_dev_is_a_disk() {
    assert!(
        disk_name("/dev/null")
            .unwrap_err()
            .contains("not a block device")
    );
    assert!(
        disk_name("/etc/hostname")
            .unwrap_err()
            .contains("not a disk")
    );
    assert!(disk_name("/dev/does-not-exist").is_err());
}

#[test]
fn only_a_partition_of_the_disk_counts_as_one() {
    let root = sysfs("lookalike");
    // Starts with the name of the disk, but has no `partition` file: it is not a partition.
    fs::create_dir_all(root.join("sda/sda-extra")).unwrap();
    fs::remove_dir_all(root.join("sda/sda1")).unwrap();
    fs::remove_dir_all(root.join("sda/sda2")).unwrap();
    fs::create_dir_all(root.join("sda/queue")).unwrap();
    assert_eq!(partitions(&root, "sda"), Vec::<String>::new());
    let busy = "/dev/sda-extra /mnt ext4\n/dev/queue /mnt ext4";
    assert_eq!(free_named(&root, busy, "sda", "/dev/sda"), Ok(()));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_device_that_is_not_there_is_not_free() {
    let root = sysfs("absent");
    assert!(free(&root, "", "/dev/does-not-exist").is_err());
    fs::remove_dir_all(root).unwrap();
}
