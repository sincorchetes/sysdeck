use super::*;

const TABLE: &str = "\
22 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw
30 22 253:3 / /var/lib/libvirt rw,relatime shared:5 master:2 - ext4 /dev/mapper/vg0-vms rw
31 22 0:50 / /var/lib/libvirt-old rw - zfs tank/old rw
32 22 8:5 / /mnt/with\\040space rw - xfs /dev/sda5 rw
33 22 8:6 / /mnt/back\\134slash rw - btrfs /dev/sda6 rw
";

fn dev(major: u32, minor: u32) -> Dev {
    Dev::new(major, minor)
}

#[test]
fn the_place_is_exact_and_gives_the_device_and_the_type() {
    let mount = mount_at(TABLE, "/var/lib/libvirt").unwrap();
    assert_eq!(mount.dev, dev(253, 3));
    assert_eq!(mount.fstype, "ext4");
    assert_eq!(mount_at(TABLE, "/").unwrap().dev, dev(8, 2));
}

#[test]
fn a_place_that_only_starts_like_another_is_not_it() {
    for place in [
        "/var/lib",
        "/var/lib/libvirt/images",
        "/var/lib/libvir",
        "/var",
        "",
        "/var/lib/libvirt/",
    ] {
        let found = mount_at(TABLE, place);
        assert!(found.is_none(), "{place}: {found:?}");
    }
    // The neighbor that starts the same is another mount, with its own device and type.
    let old = mount_at(TABLE, "/var/lib/libvirt-old").unwrap();
    assert_eq!((old.dev, old.fstype.as_str()), (dev(0, 50), "zfs"));
}

#[test]
fn what_is_mounted_over_another_is_the_one_that_counts() {
    let table = "\
10 1 8:1 / /data rw - ext4 /dev/sda1 rw
11 10 8:9 / /data rw - xfs /dev/sda9 rw
";
    let mount = mount_at(table, "/data").unwrap();
    assert_eq!((mount.dev, mount.fstype.as_str()), (dev(8, 9), "xfs"));
}

#[test]
fn the_names_that_the_kernel_escapes_are_read_back() {
    assert_eq!(mount_at(TABLE, "/mnt/with space").unwrap().dev, dev(8, 5));
    assert_eq!(mount_at(TABLE, "/mnt/back\\slash").unwrap().dev, dev(8, 6));
    assert!(mount_at(TABLE, "/mnt/with\\040space").is_none());
}

#[test]
fn any_number_of_optional_fields_may_come_before_the_dash() {
    let none = "5 1 8:1 / /a rw - ext4 /dev/sda1 rw\n";
    let three = "5 1 8:1 / /a rw shared:1 master:2 propagate_from:3 - ext4 /dev/sda1 rw\n";
    for table in [none, three] {
        assert_eq!(mount_at(table, "/a").unwrap().fstype, "ext4");
    }
}

#[test]
fn a_line_that_is_not_one_is_not_a_mount() {
    for line in [
        "",
        "garbage",
        "5 1 8:1 / /a rw - ext4",
        "5 1 8:1 / /a rw ext4 /dev/sda1 rw",
        "5 1 8-1 / /a rw - ext4 /dev/sda1 rw",
        "5 1 8:x / /a rw - ext4 /dev/sda1 rw",
        "5 1 :1 / /a rw - ext4 /dev/sda1 rw",
        "5 1 8:1 / /a\\9 rw - ext4 /dev/sda1 rw",
        "5 1 8:1 / /a\\04 rw - ext4 /dev/sda1 rw",
        "5 1 8:1 / /a\\777 rw - ext4 /dev/sda1 rw",
        "5 1 8:1 / /a\\377 rw - ext4 /dev/sda1 rw",
    ] {
        assert!(mount_at(&format!("{line}\n"), "/a").is_none(), "{line:?}");
    }
}

#[test]
fn a_dash_in_a_name_is_not_the_separator() {
    let table = "5 1 8:1 / /a-b rw shared:1 - ext4 /dev/sda1 rw\n";
    assert_eq!(mount_at(table, "/a-b").unwrap().fstype, "ext4");
}
