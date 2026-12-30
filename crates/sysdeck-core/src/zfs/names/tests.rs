use super::*;

#[test]
fn a_pool_is_a_plain_word_that_zfs_does_not_read_as_something_else() {
    for good in ["tank", "a", "tank-2", "t.a_n:k", &"a".repeat(MAX_NAME)] {
        assert!(is_pool(good), "{good}");
    }
    for bad in [
        "",
        "1tank",
        "-tank",
        "mirror",
        "mirror1",
        "raidz2",
        "log",
        "spare",
        "c0",
        "c3t0",
        "ta nk",
        "ta/nk",
        "ta\nk",
        &"a".repeat(MAX_NAME + 1),
    ] {
        assert!(!is_pool(bad), "{bad:?}");
    }
    assert!(is_pool("cat"), "only c and a digit is a disk");
}

#[test]
fn a_dataset_is_a_pool_and_names_after_slashes() {
    for good in ["tank", "tank/home", "tank/home/a.b:c_d-e"] {
        assert!(is_dataset(good), "{good}");
    }
    for bad in [
        "",
        "/tank",
        "tank/",
        "tank//a",
        "tank/./a",
        "tank/../a",
        "tank/-a",
        "tank/a b",
        "tank/a@b",
        "9/a",
    ] {
        assert!(!is_dataset(bad), "{bad:?}");
    }
    assert!(!is_dataset(&format!("tank/{}", "a".repeat(MAX_NAME))));
    assert!(is_child_dataset("tank/a") && !is_child_dataset("tank"));
}

#[test]
fn a_snapshot_is_a_dataset_and_a_label_with_no_slash() {
    assert!(is_snapshot("tank/home@monday") && is_snapshot("tank@a-1"));
    for bad in [
        "tank/home",
        "tank/home@",
        "@a",
        "tank@a/b",
        "tank@-a",
        "tank@a@b",
        "tank@a b",
        "tank/..@a",
    ] {
        assert!(!is_snapshot(bad), "{bad:?}");
    }
    assert!(is_label("a.b") && !is_label("") && !is_label("-a") && !is_label("a/b"));
}

#[test]
fn a_guid_is_digits() {
    assert!(is_guid("1") && is_guid("18446744073709551615"));
    for bad in ["", "-1", "1a", " 1", "123456789012345678901"] {
        assert!(!is_guid(bad), "{bad:?}");
    }
}

#[test]
fn a_device_is_a_path_under_dev_with_no_dots_to_climb() {
    for good in ["/dev/sdb", "/dev/nvme0n1", "/dev/disk/by-id/ata-X_1:2"] {
        assert!(is_device(good), "{good}");
    }
    for bad in [
        "/dev/",
        "/dev",
        "sdb",
        "/etc/passwd",
        "/dev/../etc/x",
        "/dev//sdb",
        "/dev/sd b",
        "/dev/-sdb/x",
    ] {
        assert!(!is_device(bad), "{bad:?}");
    }
    assert!(!is_device(&format!("/dev/{}", "a".repeat(MAX_NAME))));
}

#[test]
fn a_mountpoint_is_a_word_or_a_path_the_system_does_not_stand_on() {
    for good in [
        "none",
        "legacy",
        "/srv",
        "/srv/data",
        "/mnt/a.b",
        "/usrlocal",
        "/home/me",
    ] {
        assert!(is_mountpoint(good), "{good}");
    }
    for bad in [
        "",
        "srv",
        "/",
        "/boot",
        "/boot/efi",
        "/nix/store",
        "/usr",
        "/usr/local",
        "/var/lib",
        "/etc",
        "/proc",
        "/sys/x",
        "/dev",
        "/run/x",
        "/bin",
        "/sbin",
        "/lib",
        "/root",
        "/lib64",
        "/lib32/x",
        "/libx32",
        "/efi",
        "/opt/app",
        "/tmp",
        "/tmp/x",
        "/a/../b",
        "/a//b",
        "/a b",
        "/a:b",
    ] {
        assert!(!is_mountpoint(bad), "{bad:?}");
    }
}
