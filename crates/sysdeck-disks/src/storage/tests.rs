//! Integration tests for the UDisks2 D-Bus client against a fake `org.freedesktop.UDisks2` on a
//! private bus.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;
use zbus::{
    OwnedObjectPath, OwnedVariant, Variant, fdo, interface,
    message::{Flags, Header},
};

use super::{
    bus::{ROOT, SERVICE},
    parse::{Interfaces, Objects, Properties},
    *,
};
use crate::model::{ALIGN, Space};

type Calls = Arc<Mutex<Vec<(String, bool)>>>;

fn interactive(header: &Header<'_>) -> bool {
    header
        .primary()
        .flags()
        .contains(Flags::ALLOW_INTERACTIVE_AUTH)
}

fn kv<T: Into<Variant<'static>>>(k: &str, v: T) -> (String, OwnedVariant) {
    (k.into(), OwnedVariant::try_from(v.into()).unwrap())
}

fn managed_objects() -> Objects {
    let mut objects = Objects::new();
    let drive_path = OwnedObjectPath::try_from("/org/freedesktop/UDisks2/drives/USB_1").unwrap();
    let drive_ifs = Interfaces::from([
        (
            "org.freedesktop.UDisks2.Drive".into(),
            Properties::from([
                kv("Vendor", "SanDisk"),
                kv("Model", "Ultra\x1b[31m"),
                kv("Size", 64_000_000_000_u64),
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
    ]);
    objects.insert(drive_path.clone(), drive_ifs);

    let part_path =
        OwnedObjectPath::try_from("/org/freedesktop/UDisks2/block_devices/sdb1").unwrap();
    let part_ifs = Interfaces::from([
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
            "org.freedesktop.UDisks2.Filesystem".into(),
            Properties::from([kv("MountPoints", vec![b"/run/media/ana/USB\0".to_vec()])]),
        ),
    ]);
    objects.insert(part_path, part_ifs);
    objects.insert(
        OwnedObjectPath::try_from("/org/evil/block_devices/sda").unwrap(),
        Interfaces::new(),
    );
    objects
}

struct FakeManager;

#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl FakeManager {
    fn get_managed_objects(&self) -> Objects {
        managed_objects()
    }
}

struct FakeBlock(Calls);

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

    fn unmount(&self, _options: HashMap<String, OwnedVariant>, #[zbus(header)] header: Header<'_>) {
        self.0
            .lock()
            .unwrap()
            .push(("unmount".into(), interactive(&header)));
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

struct FakePartition(Calls);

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

struct FakeEncrypted(Calls);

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

fn fake_space(_mount: &str) -> Option<Space> {
    Some(Space {
        total: 100 * ALIGN,
        available: 40 * ALIGN,
    })
}

#[tokio::test]
async fn drives_smart_blocks_and_space_are_read_and_rogue_paths_dropped() {
    let bus = PrivateBus::start();
    let _svc = bus
        .builder()
        .name(SERVICE)
        .serve_at(ROOT, FakeManager)
        .build()
        .await
        .unwrap();
    let snap = Bus::over(bus.connect().await, fake_space)
        .read()
        .await
        .unwrap();
    assert_eq!(snap.drives.len(), 1);
    assert_eq!(snap.drives[0].model, "SanDisk Ultra?[31m");
    let smart = snap.drives[0].smart.as_ref().unwrap();
    assert_eq!(
        (smart.temperature_c, smart.power_on_hours),
        (Some(37), Some(2))
    );
    assert_eq!(snap.blocks.len(), 1);
    assert_eq!(snap.blocks[0].device, "/dev/sdb1");
    assert_eq!(snap.blocks[0].space.unwrap().percent_used(), 60);
}

#[tokio::test]
async fn mount_unlock_and_shrink_versus_grow_resize_order_are_enforced() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let part = "/org/freedesktop/UDisks2/block_devices/sdb1";
    let _svc = bus
        .builder()
        .name(SERVICE)
        .serve_at(part, FakeBlock(calls.clone()))
        .serve_at(part, FakePartition(calls.clone()))
        .serve_at(part, FakeEncrypted(calls.clone()))
        .build()
        .await
        .unwrap();
    let client = Bus::over(bus.connect().await, fake_space);
    client
        .act(Action::Mount { block: part.into() })
        .await
        .unwrap();
    client
        .act(Action::Unlock {
            block: part.into(),
            passphrase: "secret".into(),
        })
        .await
        .unwrap();
    // Shrinking: filesystem MUST resize before partition!
    client
        .act(Action::ResizePartition {
            partition: part.into(),
            current_size: 100,
            new_size: 50,
            has_filesystem: true,
        })
        .await
        .unwrap();
    // Growing: partition MUST resize before filesystem!
    client
        .act(Action::ResizePartition {
            partition: part.into(),
            current_size: 50,
            new_size: 120,
            has_filesystem: true,
        })
        .await
        .unwrap();
    // Path outside `/org/freedesktop/UDisks2/` is refused before touching the bus.
    assert!(
        client
            .act(Action::Unmount {
                block: "/org/evil/p1".into()
            })
            .await
            .is_err()
    );
    assert_eq!(
        *calls.lock().unwrap(),
        [
            ("mount".to_owned(), true),
            ("unlock len=6".to_owned(), true),
            ("fs_resize 50".to_owned(), true),
            ("part_resize 50".to_owned(), true),
            ("part_resize 120".to_owned(), true),
            ("fs_resize 0".to_owned(), true),
        ]
    );
}

#[tokio::test]
async fn missing_udisks2_is_reported_as_no_service() {
    let bus = PrivateBus::start();
    let client = Bus::over(bus.connect().await, fake_space);
    assert_eq!(client.read().await, Err(Trouble::NoService));
}
