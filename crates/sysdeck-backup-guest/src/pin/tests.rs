#![allow(clippy::unwrap_used)]

use sysdeck_machine_spec::{HostPath, PoolName, VolumeName};

use super::*;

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

#[test]
fn the_order_of_the_disks_does_not_change_the_pin_and_their_number_does() {
    let (a, b) = (file("/a.img", true), block("/dev/vg/b"));
    assert_eq!(
        DiskPin::of(&[a.clone(), b.clone()]),
        DiskPin::of(&[b.clone(), a.clone()])
    );
    assert_ne!(
        DiskPin::of(std::slice::from_ref(&a)),
        DiskPin::of(&[a.clone(), a.clone()])
    );
    assert_ne!(DiskPin::of(&[]), DiskPin::of(&[a]));
}

#[test]
fn what_a_freeze_depends_on_changes_the_pin() {
    let base = DiskPin::of(&[file("/a.img", true)]);
    for other in [
        file("/b.img", true),
        file("/a.img", false),
        block("/a.img"),
        GuestDisk {
            source: GuestDiskSource::Network,
            writable: true,
        },
        GuestDisk {
            source: GuestDiskSource::Other,
            writable: true,
        },
    ] {
        assert_ne!(DiskPin::of(std::slice::from_ref(&other)), base, "{other:?}");
    }
}

#[test]
fn two_names_cannot_pass_for_one_another() {
    let volume = |pool: &str, name: &str| GuestDisk {
        source: GuestDiskSource::PoolVolume {
            pool: PoolName::new(pool).unwrap(),
            name: VolumeName::new(name).unwrap(),
        },
        writable: true,
    };
    assert_ne!(
        DiskPin::of(&[volume("ab", "c")]),
        DiskPin::of(&[volume("a", "bc")])
    );
}

#[test]
fn the_pin_is_a_fixed_value_so_that_a_change_of_the_form_is_seen() {
    let pin = DiskPin::of(&[file("/var/lib/libvirt/images/a.qcow2", true)]);
    assert_eq!(
        pin.to_string(),
        "9fcfb10087aa59c0444eec59996379dd1c010fbbc866343e08ed2a78e02f1f83"
    );
}

#[test]
fn hex_goes_both_ways_and_only_in_lower_case_and_64_digits() {
    let pin = DiskPin::of(&[file("/a.img", true)]);
    assert_eq!(DiskPin::from_hex(&pin.to_string()), Some(pin));
    let text = pin.to_string();
    assert_eq!(DiskPin::from_hex(&text.to_uppercase()), None);
    assert_eq!(DiskPin::from_hex(&text[1..]), None);
    assert_eq!(DiskPin::from_hex(&format!("{text}0")), None);
    assert_eq!(DiskPin::from_hex(&"g".repeat(64)), None);
    assert_eq!(DiskPin::from_hex(""), None);
    assert_eq!(DiskPin::from_hex(&"é".repeat(32)), None);
    assert_eq!(DiskPin::from_bytes(*pin.as_bytes()), pin);
}
