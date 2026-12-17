//! Fake `org.freedesktop.UDisks2` D-Bus objects for client integration tests.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use zbus::{
    OwnedObjectPath, OwnedVariant, Variant, fdo, interface,
    message::{Flags, Header},
};

use super::parse::{Interfaces, Objects, Properties};
use crate::model::ALIGN;

pub(super) type Calls = Arc<Mutex<Vec<(String, bool)>>>;

fn interactive(header: &Header<'_>) -> bool {
    header
        .primary()
        .flags()
        .contains(Flags::ALLOW_INTERACTIVE_AUTH)
}

fn kv<T: Into<Variant<'static>>>(k: &str, v: T) -> (String, OwnedVariant) {
    (k.into(), OwnedVariant::try_from(v.into()).unwrap())
}

pub(super) fn managed_objects(mounted: bool) -> Objects {
    let mut objects = Objects::new();
    let drive_path = OwnedObjectPath::try_from("/org/freedesktop/UDisks2/drives/USB_1").unwrap();
    objects.insert(
        drive_path.clone(),
        Interfaces::from([
            (
                "org.freedesktop.UDisks2.Drive".into(),
                Properties::from([
                    kv("Vendor", "SanDisk"),
                    kv("Model", "Ultra\x1b[31m"),
                    kv("Size", 300 * ALIGN),
                    kv("ConnectionBus", "usb"),
                    kv("Removable", true),
                    kv("CanPowerOff", true),
                ]),
            ),
            (
                "org.freedesktop.UDisks2.Drive.Ata".into(),
                Properties::from([
                    kv("SmartSupported", true),
                    kv("SmartEnabled", true),
                    kv("SmartFailing", false),
                    kv("SmartTemperature", 310.15_f64),
                    kv("SmartPowerOnSeconds", 7200_u64),
                ]),
            ),
        ]),
    );
    let disk_path =
        OwnedObjectPath::try_from("/org/freedesktop/UDisks2/block_devices/sdb").unwrap();
    objects.insert(
        disk_path.clone(),
        Interfaces::from([
            (
                "org.freedesktop.UDisks2.Block".into(),
                Properties::from([
                    kv("Device", b"/dev/sdb\0".to_vec()),
                    kv("Drive", drive_path.clone()),
                    kv("Size", 300 * ALIGN),
                ]),
            ),
            (
                "org.freedesktop.UDisks2.PartitionTable".into(),
                Properties::from([kv("Type", "gpt")]),
            ),
        ]),
    );
    let mounts: Vec<Vec<u8>> = if mounted {
        vec![b"/run/media/ana/USB\0".to_vec()]
    } else {
        Vec::new()
    };
    objects.insert(
        OwnedObjectPath::try_from("/org/freedesktop/UDisks2/block_devices/sdb1").unwrap(),
        Interfaces::from([
            (
                "org.freedesktop.UDisks2.Block".into(),
                Properties::from([
                    kv("Device", b"/dev/sdb1\0".to_vec()),
                    kv("Drive", drive_path),
                    kv("Size", 100 * ALIGN),
                    kv("IdUsage", "filesystem"),
                    kv("IdType", "ext4"),
                    kv("IdLabel", "USB"),
                    kv("IdUUID", "1234-5678"),
                ]),
            ),
            (
                "org.freedesktop.UDisks2.Partition".into(),
                Properties::from([
                    kv("Number", 1_u32),
                    kv("Offset", ALIGN),
                    kv("Size", 100 * ALIGN),
                    kv("Table", disk_path),
                ]),
            ),
            (
                "org.freedesktop.UDisks2.Filesystem".into(),
                Properties::from([kv("MountPoints", mounts)]),
            ),
        ]),
    );
    objects.insert(
        OwnedObjectPath::try_from("/org/evil/block_devices/sda").unwrap(),
        Interfaces::new(),
    );
    objects
}

pub(super) struct FakeManager(pub Arc<Mutex<bool>>);

#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl FakeManager {
    fn get_managed_objects(&self) -> Objects {
        managed_objects(*self.0.lock().unwrap())
    }
}

pub(super) struct FakeBlock(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl FakeBlock {
    fn mount(
        &self,
        _options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
    ) -> String {
        self.0
            .lock()
            .unwrap()
            .push(("mount".into(), interactive(&header)));
        "/run/media/ana/USB".into()
    }

    fn resize(
        &self,
        size: u64,
        _options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
    ) {
        self.0
            .lock()
            .unwrap()
            .push((format!("fs_resize {size}"), interactive(&header)));
    }
}

/// A drive with the ATA SMART interface; the call is noted.
pub(super) struct FakeAta(pub Calls, pub bool);

#[interface(name = "org.freedesktop.UDisks2.Drive.Ata")]
impl FakeAta {
    fn smart_update(&self, _options: HashMap<String, OwnedVariant>) -> fdo::Result<()> {
        self.0.lock().unwrap().push(("ata_smart".into(), true));
        if self.1 {
            return Err(fdo::Error::Failed("the disk said no".into()));
        }
        Ok(())
    }
}

pub(super) struct FakeNvme(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.NVMe.Controller")]
impl FakeNvme {
    fn smart_update(&self, _options: HashMap<String, OwnedVariant>) {
        self.0.lock().unwrap().push(("nvme_smart".into(), true));
    }
}

pub(super) struct FakePartition(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.Partition")]
impl FakePartition {
    fn resize(
        &self,
        size: u64,
        _options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
    ) {
        self.0
            .lock()
            .unwrap()
            .push((format!("part_resize {size}"), interactive(&header)));
    }

    fn delete(&self, _options: HashMap<String, OwnedVariant>, #[zbus(header)] header: Header<'_>) {
        self.0
            .lock()
            .unwrap()
            .push(("part_delete".into(), interactive(&header)));
    }
}

pub(super) struct FakeEncrypted(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.Encrypted")]
impl FakeEncrypted {
    fn unlock(
        &self,
        passphrase: String,
        _options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<OwnedObjectPath> {
        self.0.lock().unwrap().push((
            format!("unlock len={}", passphrase.len()),
            interactive(&header),
        ));
        Ok(OwnedObjectPath::try_from("/org/freedesktop/UDisks2/block_devices/dm_0").unwrap())
    }
}
