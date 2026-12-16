//! A fake `org.freedesktop.UDisks2` with the Btrfs module, for the tests of the client.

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

pub(super) const SDA1: &str = "/org/freedesktop/UDisks2/block_devices/sda1";
pub(super) const SDB1: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";
pub(super) const SDC: &str = "/org/freedesktop/UDisks2/block_devices/sdc";
pub(super) const SDD: &str = "/org/freedesktop/UDisks2/block_devices/sdd";

fn kv<T: Into<Variant<'static>>>(k: &str, v: T) -> (String, OwnedVariant) {
    (k.into(), OwnedVariant::try_from(v.into()).unwrap())
}

fn interactive(header: &Header<'_>) -> bool {
    header
        .primary()
        .flags()
        .contains(Flags::ALLOW_INTERACTIVE_AUTH)
}

fn btrfs_block(device: &str, mount: Option<&str>) -> Interfaces {
    let mut ifs = Interfaces::from([
        (
            "org.freedesktop.UDisks2.Block".to_owned(),
            Properties::from([
                kv("Device", format!("{device}\0").into_bytes()),
                kv("Size", 1_u64 << 30),
                kv("IdUUID", "u-1"),
                kv("IdType", "btrfs"),
            ]),
        ),
        (
            "org.freedesktop.UDisks2.Filesystem.BTRFS".to_owned(),
            Properties::from([kv("label", "data"), kv("used", 1_u64 << 20)]),
        ),
    ]);
    let mounts = mount
        .map(|m| vec![format!("{m}\0").into_bytes()])
        .unwrap_or_default();
    ifs.insert(
        "org.freedesktop.UDisks2.Filesystem".into(),
        Properties::from([kv("MountPoints", mounts)]),
    );
    ifs
}

fn free_block(device: &str) -> Interfaces {
    Interfaces::from([(
        "org.freedesktop.UDisks2.Block".to_owned(),
        Properties::from([
            kv("Device", format!("{device}\0").into_bytes()),
            kv("Size", 1_u64 << 30),
        ]),
    )])
}

/// A filesystem of two devices mounted at `mount`, and two free disks.
pub(super) fn objects(mount: &str) -> Objects {
    let path = |p: &str| OwnedObjectPath::try_from(p).unwrap();
    Objects::from([
        (path(SDA1), btrfs_block("/dev/sda1", Some(mount))),
        (path(SDB1), btrfs_block("/dev/sdb1", None)),
        (path(SDC), free_block("/dev/sdc")),
        (path(SDD), free_block("/dev/sdd")),
    ])
}

pub(super) struct FakeObjects(pub Arc<Mutex<String>>);

#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl FakeObjects {
    fn get_managed_objects(&self) -> Objects {
        objects(&self.0.lock().unwrap())
    }
}

type Options = HashMap<String, OwnedVariant>;

fn note(calls: &Calls, what: String, header: &Header<'_>) {
    calls.lock().unwrap().push((what, interactive(header)));
}

pub(super) struct FakeFs(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.Filesystem.BTRFS")]
impl FakeFs {
    fn get_subvolumes(&self, _only: bool, _o: Options) -> (Vec<(u64, u64, String)>, i32) {
        (vec![(256, 5, "home".into()), (257, 5, "snap".into())], 2)
    }

    fn add_device(&self, device: OwnedObjectPath, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("add {}", device.as_str()), &h);
    }

    fn remove_device(&self, device: OwnedObjectPath, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("remove {}", device.as_str()), &h);
    }

    fn create_subvolume(&self, name: String, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("subvolume {name}"), &h);
    }

    fn remove_subvolume(&self, name: String, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("remove subvolume {name}"), &h);
    }

    fn create_snapshot(
        &self,
        source: String,
        dest: String,
        ro: bool,
        _o: Options,
        #[zbus(header)] h: Header<'_>,
    ) {
        note(&self.0, format!("snapshot {source} {dest} ro={ro}"), &h);
    }

    fn set_label(&self, label: String, _o: Options, #[zbus(header)] h: Header<'_>) {
        note(&self.0, format!("label {label}"), &h);
    }
}

pub(super) struct FakeManager(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.Manager.BTRFS")]
impl FakeManager {
    fn create_volume(
        &self,
        devices: Vec<OwnedObjectPath>,
        label: String,
        data: String,
        metadata: String,
        _o: Options,
        #[zbus(header)] h: Header<'_>,
        // The real one answers nothing: found on a real UDisks2, where the filesystem is then
        // looked for by its label.
    ) -> fdo::Result<()> {
        let names: Vec<&str> = devices.iter().map(|d| d.as_str()).collect();
        note(
            &self.0,
            format!("create {label} {data} {metadata} {}", names.join(",")),
            &h,
        );
        Ok(())
    }
}
