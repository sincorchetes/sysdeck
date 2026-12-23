#![allow(clippy::unwrap_used)]

use sysdeck_backup_snap::{FsUuid, LvmName, SubvolumePath, ZfsName};
use sysdeck_machine_spec::{HostPath, PoolName, VolumeName};

use super::*;
use crate::{fake::FakeHost, reach::MAX_DEPTH};

const LV: Dev = Dev {
    major: 253,
    minor: 3,
};
const OTHER_LV: Dev = Dev {
    major: 253,
    minor: 4,
};
const CRYPT: Dev = Dev {
    major: 253,
    minor: 9,
};
const DISK: Dev = Dev { major: 8, minor: 1 };
const ROOT_FS: Dev = Dev { major: 8, minor: 2 };

const TABLE: &str = "\
22 1 8:2 / / rw - ext4 /dev/sda2 rw
30 22 253:3 / /var/lib/libvirt rw shared:5 - ext4 /dev/mapper/vg0-vms rw
";

fn lvm() -> VolumeOfRun {
    VolumeOfRun {
        source: Source::Lvm {
            vg: LvmName::new("vg0").unwrap(),
            lv: LvmName::new("vms").unwrap(),
        },
        mount_point: "/var/lib/libvirt".to_owned(),
    }
}

/// A machine whose logical volume is mounted where root says.
fn host() -> FakeHost {
    FakeHost::new()
        .mounts(TABLE)
        .block("/dev/vg0/vms", LV)
        .block("/dev/vg0/other", OTHER_LV)
        .made_of(OTHER_LV, &[DISK])
        .made_of(CRYPT, &[LV])
}

fn file(path: &str, writable: bool) -> GuestDisk {
    GuestDisk {
        source: GuestDiskSource::File(HostPath::new(path).unwrap()),
        writable,
    }
}

fn block(path: &str) -> GuestDisk {
    GuestDisk {
        source: GuestDiskSource::Block(HostPath::new(path).unwrap()),
        writable: true,
    }
}

fn of(source: GuestDiskSource) -> GuestDisk {
    GuestDisk {
        source,
        writable: true,
    }
}

/// Where the only disk of a machine is.
fn one(host: &FakeHost, run: &VolumeOfRun, disk: GuestDisk) -> Placement {
    let mut placed = place_disks(host, run, &[disk]);
    assert_eq!(placed.len(), 1);
    placed.remove(0).placement
}

fn on_run(run: &VolumeOfRun) -> Placement {
    Placement::OnRun(run.source.clone())
}

#[test]
fn a_file_is_on_the_volume_when_the_file_system_that_holds_it_is_the_one_mounted_there() {
    let host = host()
        .file("/var/lib/libvirt/images/a.qcow2", LV)
        .file("/srv/b.qcow2", ROOT_FS);
    assert_eq!(
        one(&host, &lvm(), file("/var/lib/libvirt/images/a.qcow2", true)),
        on_run(&lvm())
    );
    assert_eq!(
        one(&host, &lvm(), file("/srv/b.qcow2", true)),
        Placement::OutsideRun
    );
}

#[test]
fn the_name_of_the_path_decides_nothing() {
    // It starts like the volume and is on the root file system; and it does not start like it and is on the volume.
    let host = host()
        .file("/var/lib/libvirt/looks-like-it.img", ROOT_FS)
        .file("/elsewhere/bind-mount-of-the-volume.img", LV);
    assert_eq!(
        one(
            &host,
            &lvm(),
            file("/var/lib/libvirt/looks-like-it.img", true)
        ),
        Placement::OutsideRun
    );
    assert_eq!(
        one(
            &host,
            &lvm(),
            file("/elsewhere/bind-mount-of-the-volume.img", true)
        ),
        on_run(&lvm())
    );
}

#[test]
fn a_file_that_cannot_be_looked_at_or_is_not_a_file_is_not_known() {
    let host = host().other("/var/lib/libvirt/dir");
    for path in ["/var/lib/libvirt/missing.img", "/var/lib/libvirt/dir"] {
        assert_eq!(
            one(&host, &lvm(), file(path, true)),
            Placement::Unplaced,
            "{path}"
        );
    }
}

#[test]
fn a_link_that_leads_to_a_device_is_that_device() {
    // `identify` follows links: what the path leads to is a block device, and a `File` that leads to
    // one is placed as a device is.
    let host = host().block("/var/lib/libvirt/disk-link", LV);
    assert_eq!(
        one(&host, &lvm(), file("/var/lib/libvirt/disk-link", true)),
        on_run(&lvm())
    );
    let elsewhere = host.block("/var/lib/libvirt/other-link", OTHER_LV);
    assert_eq!(
        one(
            &elsewhere,
            &lvm(),
            file("/var/lib/libvirt/other-link", true)
        ),
        Placement::OutsideRun
    );
}

#[test]
fn nothing_proves_the_volume_when_the_mount_is_not_there_or_is_not_the_logical_volume() {
    let files = |host: FakeHost| {
        host.file("/var/lib/libvirt/a.img", LV)
            .file("/srv/b.img", ROOT_FS)
    };
    let cases = [
        // The table has no mount at the place root recorded.
        files(
            FakeHost::new()
                .mounts("22 1 8:2 / / rw - ext4 /dev/sda2 rw\n")
                .block("/dev/vg0/vms", LV),
        ),
        // The place is a mount, but of another device than the logical volume.
        files(
            FakeHost::new()
                .mounts("30 22 253:5 / /var/lib/libvirt rw - ext4 /dev/x rw\n")
                .block("/dev/vg0/vms", LV),
        ),
        // The logical volume is not there.
        files(FakeHost::new().mounts(TABLE)),
        // The path of the logical volume is not a block device.
        files(FakeHost::new().mounts(TABLE).file("/dev/vg0/vms", LV)),
        // The table cannot be read.
        files(FakeHost::new().block("/dev/vg0/vms", LV)),
    ];
    for host in cases {
        for path in ["/var/lib/libvirt/a.img", "/srv/b.img"] {
            assert_eq!(
                one(&host, &lvm(), file(path, true)),
                Placement::Unplaced,
                "{path}"
            );
        }
    }
}

#[test]
fn a_block_device_is_the_volume_or_is_made_of_it() {
    let host = host()
        .block("/dev/mapper/crypt", CRYPT)
        .block("/dev/other", OTHER_LV);
    assert_eq!(one(&host, &lvm(), block("/dev/vg0/vms")), on_run(&lvm()));
    assert_eq!(
        one(&host, &lvm(), block("/dev/mapper/crypt")),
        on_run(&lvm())
    );
    assert_eq!(
        one(&host, &lvm(), block("/dev/other")),
        Placement::OutsideRun
    );
}

#[test]
fn a_block_device_whose_make_up_cannot_be_followed_to_its_end_is_not_known() {
    let deep = (0..=MAX_DEPTH as u32).fold(host().block("/dev/deep", Dev::new(7, 0)), |host, n| {
        host.made_of(Dev::new(7, n), &[Dev::new(7, n + 1)])
    });
    assert_eq!(one(&deep, &lvm(), block("/dev/deep")), Placement::Unplaced);
    let wide = host().block("/dev/wide", Dev::new(6, 0)).made_of(
        Dev::new(6, 0),
        &(1..=70).map(|n| Dev::new(6, n)).collect::<Vec<_>>(),
    );
    assert_eq!(one(&wide, &lvm(), block("/dev/wide")), Placement::Unplaced);
    let looped = host()
        .block("/dev/loop", Dev::new(5, 0))
        .made_of(Dev::new(5, 0), &[Dev::new(5, 1)])
        .made_of(Dev::new(5, 1), &[Dev::new(5, 0)]);
    assert_eq!(
        one(&looped, &lvm(), block("/dev/loop")),
        Placement::Unplaced
    );
    let unreadable = host()
        .block("/dev/bad", Dev::new(4, 0))
        .unreadable(Dev::new(4, 0));
    assert_eq!(
        one(&unreadable, &lvm(), block("/dev/bad")),
        Placement::Unplaced
    );
    assert_eq!(
        one(&host(), &lvm(), block("/dev/missing")),
        Placement::Unplaced
    );
}

#[test]
fn a_disk_over_the_network_is_outside_and_what_is_not_understood_is_not_known() {
    let host = FakeHost::new();
    assert_eq!(
        one(&host, &lvm(), of(GuestDiskSource::Network)),
        Placement::OutsideRun
    );
    assert_eq!(
        one(&host, &lvm(), of(GuestDiskSource::Other)),
        Placement::Unplaced
    );
    let volume = GuestDiskSource::PoolVolume {
        pool: PoolName::new("default").unwrap(),
        name: VolumeName::new("a.qcow2").unwrap(),
    };
    assert_eq!(one(&host, &lvm(), of(volume)), Placement::Unplaced);
}

#[test]
fn the_order_and_whether_a_disk_is_written_are_kept() {
    let host = host()
        .file("/var/lib/libvirt/a.img", LV)
        .file("/srv/b.img", ROOT_FS);
    let placed = place_disks(
        &host,
        &lvm(),
        &[
            file("/srv/b.img", false),
            file("/var/lib/libvirt/a.img", true),
            of(GuestDiskSource::Network),
        ],
    );
    let seen: Vec<(Placement, bool)> = placed
        .into_iter()
        .map(|d| (d.placement, d.writable))
        .collect();
    assert_eq!(
        seen,
        [
            (Placement::OutsideRun, false),
            (on_run(&lvm()), true),
            (Placement::OutsideRun, true)
        ]
    );
    assert_eq!(place_disks(&host, &lvm(), &[]), []);
}

fn zfs() -> VolumeOfRun {
    VolumeOfRun {
        source: Source::Zfs(ZfsName::new("tank/vms").unwrap()),
        mount_point: "/tank/vms".to_owned(),
    }
}

fn btrfs() -> VolumeOfRun {
    VolumeOfRun {
        source: Source::Btrfs {
            fs: FsUuid::new("d850e6f5-459f-44da-b3be-9a0168fd2c10").unwrap(),
            subvolume: SubvolumePath::new("@vms").unwrap(),
        },
        mount_point: "/srv/vms".to_owned(),
    }
}

#[test]
fn a_dataset_and_a_subvolume_are_known_by_the_file_system_mounted_there_and_its_type() {
    let table = "\
40 22 0:50 / /tank/vms rw - zfs tank/vms rw
41 22 0:51 / /srv/vms rw - btrfs /dev/sdb rw
";
    let host = FakeHost::new()
        .mounts(table)
        .file("/tank/vms/a.img", Dev::new(0, 50))
        .file("/srv/vms/a.img", Dev::new(0, 51))
        .file("/srv/vms/nested/b.img", Dev::new(0, 77));
    assert_eq!(
        one(&host, &zfs(), file("/tank/vms/a.img", true)),
        on_run(&zfs())
    );
    assert_eq!(
        one(&host, &zfs(), file("/srv/vms/a.img", true)),
        Placement::OutsideRun
    );
    assert_eq!(
        one(&host, &btrfs(), file("/srv/vms/a.img", true)),
        on_run(&btrfs())
    );
    // A subvolume inside another has a device of its own, and is not in the snapshot.
    assert_eq!(
        one(&host, &btrfs(), file("/srv/vms/nested/b.img", true)),
        Placement::OutsideRun
    );
}

#[test]
fn a_place_that_is_not_of_the_type_of_the_layer_is_not_the_volume() {
    let table = "\
40 22 0:50 / /tank/vms rw - ext4 /dev/sdc rw
41 22 0:51 / /srv/vms rw - xfs /dev/sdb rw
";
    let host = FakeHost::new()
        .mounts(table)
        .file("/tank/vms/a.img", Dev::new(0, 50))
        .file("/srv/vms/a.img", Dev::new(0, 51));
    assert_eq!(
        one(&host, &zfs(), file("/tank/vms/a.img", true)),
        Placement::Unplaced
    );
    assert_eq!(
        one(&host, &btrfs(), file("/srv/vms/a.img", true)),
        Placement::Unplaced
    );
}

#[test]
fn a_block_device_is_never_placed_for_a_dataset_or_a_subvolume() {
    let table = "\
40 22 0:50 / /tank/vms rw - zfs tank/vms rw
41 22 0:51 / /srv/vms rw - btrfs /dev/sdb rw
";
    let host = FakeHost::new()
        .mounts(table)
        .block("/dev/sdx", Dev::new(8, 33));
    assert_eq!(one(&host, &zfs(), block("/dev/sdx")), Placement::Unplaced);
    assert_eq!(one(&host, &btrfs(), block("/dev/sdx")), Placement::Unplaced);
}
