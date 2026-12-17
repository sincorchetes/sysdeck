//! A fake `org.freedesktop.UDisks2` with the LVM2 module, for the tests of the client.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use zbus::{
    OwnedObjectPath, OwnedVariant, Variant, fdo, interface,
    message::{Flags, Header},
};

use crate::props::{Interfaces, Objects, Properties};

/// What was called, and whether it asked polkit to be interactive.
pub(super) type Calls = Arc<Mutex<Vec<(String, bool)>>>;

pub(super) const GROUP: &str = "/org/freedesktop/UDisks2/lvm/data";
pub(super) const ROOT_LV: &str = "/org/freedesktop/UDisks2/lvm/data/root";
pub(super) const HOME_LV: &str = "/org/freedesktop/UDisks2/lvm/data/home";
pub(super) const SDA1: &str = "/org/freedesktop/UDisks2/block_devices/sda1";
pub(super) const SDB1: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";
pub(super) const SDC: &str = "/org/freedesktop/UDisks2/block_devices/sdc";
pub(super) const SDD: &str = "/org/freedesktop/UDisks2/block_devices/sdd";
pub(super) const FACE: &str = "/org/freedesktop/UDisks2/block_devices/dm_0";

fn kv<T: Into<Variant<'static>>>(k: &str, v: T) -> (String, OwnedVariant) {
    (k.into(), OwnedVariant::try_from(v.into()).unwrap())
}

fn interactive(header: &Header<'_>) -> bool {
    header
        .primary()
        .flags()
        .contains(Flags::ALLOW_INTERACTIVE_AUTH)
}

fn block(device: &str, pv: Option<u64>) -> Interfaces {
    let items = vec![
        kv("Device", format!("{device}\0").into_bytes()),
        kv("Size", 1_u64 << 30),
    ];
    let mut ifs = Interfaces::from([(
        "org.freedesktop.UDisks2.Block".to_owned(),
        Properties::from_iter(items),
    )]);
    if let Some(free) = pv {
        let group = OwnedObjectPath::try_from(GROUP).unwrap();
        ifs.insert(
            "org.freedesktop.UDisks2.PhysicalVolume".into(),
            Properties::from([kv("VolumeGroup", group), kv("FreeSize", free)]),
        );
    }
    ifs
}

fn volume(name: &str, active: bool, face: Option<&str>) -> Interfaces {
    let path = |p: &str| OwnedObjectPath::try_from(p).unwrap();
    let mut items = vec![
        kv("VolumeGroup", path(GROUP)),
        kv("Name", name.to_owned()),
        kv("UUID", format!("lv-{name}")),
        kv("Size", 1_u64 << 29),
        kv("Type", "block"),
        kv("Active", active),
    ];
    if let Some(face) = face {
        items.push(kv("BlockDevice", path(face)));
    }
    Interfaces::from([(
        "org.freedesktop.UDisks2.LogicalVolume".to_owned(),
        Properties::from_iter(items),
    )])
}

/// A group of two devices with `root` active and `home` not, and two free disks.
pub(super) fn objects(mounted: bool) -> Objects {
    let path = |p: &str| OwnedObjectPath::try_from(p).unwrap();
    let group = Interfaces::from([(
        "org.freedesktop.UDisks2.VolumeGroup".to_owned(),
        Properties::from([
            kv("Name", "data"),
            kv("UUID", "vg-1"),
            kv("Size", 2_u64 << 30),
            kv("FreeSize", 1_u64 << 30),
        ]),
    )]);
    let mounts = if mounted {
        vec![b"/mnt/data\0".to_vec()]
    } else {
        Vec::new()
    };
    let mut face = block("/dev/dm-0", None);
    face.insert(
        "org.freedesktop.UDisks2.Filesystem".into(),
        Properties::from([kv("MountPoints", mounts)]),
    );
    Objects::from([
        (path(GROUP), group),
        (path(ROOT_LV), volume("root", true, Some(FACE))),
        (path(HOME_LV), volume("home", false, None)),
        (path(SDA1), block("/dev/sda1", Some(0))),
        (path(SDB1), block("/dev/sdb1", Some(1 << 30))),
        (path(SDC), block("/dev/sdc", None)),
        (path(SDD), block("/dev/sdd", None)),
        (path(FACE), face),
    ])
}

pub(super) struct FakeObjects(pub Arc<Mutex<bool>>);

#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl FakeObjects {
    fn get_managed_objects(&self) -> Objects {
        objects(*self.0.lock().unwrap())
    }
}

type Options = HashMap<String, OwnedVariant>;

fn note(calls: &Calls, what: String, header: &Header<'_>) {
    calls.lock().unwrap().push((what, interactive(header)));
}

pub(super) struct FakeGroup(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.VolumeGroup")]
impl FakeGroup {
    fn delete(&self, wipe: bool, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("delete group wipe={wipe}"), &h);
    }

    fn add_device(&self, block: OwnedObjectPath, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("add {}", block.as_str()), &h);
    }

    fn remove_device(
        &self,
        block: OwnedObjectPath,
        wipe: bool,
        _o: Options,
        #[zbus(header)] h: Header<'_>,
    ) {
        note(
            &self.0,
            format!("remove {} wipe={wipe}", block.as_str()),
            &h,
        );
    }

    fn empty_device(&self, block: OwnedObjectPath, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("empty {}", block.as_str()), &h);
    }

    fn create_plain_volume(
        &self,
        name: String,
        size: u64,
        _o: Options,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<OwnedObjectPath> {
        note(&self.0, format!("volume {name} {size}"), &h);
        Ok(OwnedObjectPath::try_from(ROOT_LV).unwrap())
    }
}

pub(super) struct FakeVolume(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.LogicalVolume")]
impl FakeVolume {
    fn activate(&self, _o: Options, #[zbus(header)] h: Header<'_>) -> fdo::Result<OwnedObjectPath> {
        note(&self.0, "activate".into(), &h);
        Ok(OwnedObjectPath::try_from(FACE).unwrap())
    }

    fn deactivate(&self, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, "deactivate".into(), &h);
    }

    fn delete(&self, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, "delete volume".into(), &h);
    }

    /// `Resize (t new_size, a{sv} options)`: found on a real UDisks2, which refused the list of
    /// devices that was sent between the two.
    fn resize(&self, size: u64, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("resize {size}"), &h);
    }

    fn create_snapshot(
        &self,
        name: String,
        size: u64,
        _o: Options,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<OwnedObjectPath> {
        note(&self.0, format!("snapshot {name} {size}"), &h);
        Ok(OwnedObjectPath::try_from(HOME_LV).unwrap())
    }
}

pub(super) struct FakeFilesystem(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl FakeFilesystem {
    fn resize(&self, size: u64, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("filesystem resize {size}"), &h);
    }
}

pub(super) struct FakeManager(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.Manager.LVM2")]
impl FakeManager {
    fn volume_group_create(
        &self,
        name: String,
        blocks: Vec<OwnedObjectPath>,
        _o: Options,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<OwnedObjectPath> {
        let devices: Vec<&str> = blocks.iter().map(|b| b.as_str()).collect();
        note(&self.0, format!("group {name} {}", devices.join(",")), &h);
        Ok(OwnedObjectPath::try_from(GROUP).unwrap())
    }
}
