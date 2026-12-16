//! A fake `org.freedesktop.UDisks2` for the tests of the client.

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

pub(super) const ARRAY: &str = "/org/freedesktop/UDisks2/mdraid/r1";
pub(super) const SDA: &str = "/org/freedesktop/UDisks2/block_devices/sda";
pub(super) const SDB: &str = "/org/freedesktop/UDisks2/block_devices/sdb";
pub(super) const SDC: &str = "/org/freedesktop/UDisks2/block_devices/sdc";
pub(super) const SDD: &str = "/org/freedesktop/UDisks2/block_devices/sdd";
pub(super) const MD0: &str = "/org/freedesktop/UDisks2/block_devices/md0";

fn kv<T: Into<Variant<'static>>>(k: &str, v: T) -> (String, OwnedVariant) {
    (k.into(), OwnedVariant::try_from(v.into()).unwrap())
}

fn interactive(header: &Header<'_>) -> bool {
    header
        .primary()
        .flags()
        .contains(Flags::ALLOW_INTERACTIVE_AUTH)
}

fn block(device: &str, extra: Vec<(String, OwnedVariant)>) -> Interfaces {
    let mut items = vec![
        kv("Device", format!("{device}\0").into_bytes()),
        kv("Size", 1_u64 << 30),
    ];
    items.extend(extra);
    Interfaces::from([(
        "org.freedesktop.UDisks2.Block".to_owned(),
        Properties::from_iter(items),
    )])
}

/// An array of two devices, running, with its face, and a free disk.
pub(super) fn objects(mounted: bool) -> Objects {
    let path = |p: &str| OwnedObjectPath::try_from(p).unwrap();
    let mut face = block("/dev/md0", vec![kv("MDRaid", path(ARRAY))]);
    if mounted {
        face.insert(
            "org.freedesktop.UDisks2.Filesystem".into(),
            Properties::from([kv("MountPoints", vec![b"/mnt/data\0".to_vec()])]),
        );
    }
    let active: crate::raid::parse::Active = vec![
        (path(SDA), 0, vec!["in_sync".into()], 0, HashMap::new()),
        (path(SDB), 1, vec!["faulty".into()], 2, HashMap::new()),
    ];
    let array = Interfaces::from([(
        "org.freedesktop.UDisks2.MDRaid".to_owned(),
        Properties::from([
            kv("Name", "home:data"),
            kv("UUID", "u-1"),
            kv("Level", "raid1"),
            kv("Size", 1_u64 << 30),
            kv("Running", true),
            kv("Degraded", 1_u32),
            kv("NumDevices", 2_u32),
            kv("SyncAction", "idle"),
            kv("ActiveDevices", active),
        ]),
    )]);
    Objects::from([
        (path(ARRAY), array),
        (path(MD0), face),
        (
            path(SDA),
            block("/dev/sda", vec![kv("MDRaidMember", path(ARRAY))]),
        ),
        (
            path(SDB),
            block("/dev/sdb", vec![kv("MDRaidMember", path(ARRAY))]),
        ),
        (path(SDC), block("/dev/sdc", vec![])),
        (path(SDD), block("/dev/sdd", vec![])),
    ])
}

pub(super) struct FakeObjects(pub Arc<Mutex<bool>>);

#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl FakeObjects {
    fn get_managed_objects(&self) -> Objects {
        objects(*self.0.lock().unwrap())
    }
}

pub(super) struct FakeRaid(pub Calls);

impl FakeRaid {
    fn note(&self, what: String, header: &Header<'_>) {
        self.0.lock().unwrap().push((what, interactive(header)));
    }
}

type Options = HashMap<String, OwnedVariant>;

#[interface(name = "org.freedesktop.UDisks2.MDRaid")]
impl FakeRaid {
    fn start(&self, _o: Options, #[zbus(header)] h: Header<'_>) {
        self.note("start".into(), &h);
    }

    fn stop(&self, _o: Options, #[zbus(header)] h: Header<'_>) {
        self.note("stop".into(), &h);
    }

    fn delete(&self, _o: Options, #[zbus(header)] h: Header<'_>) {
        self.note("delete".into(), &h);
    }

    fn request_sync_action(
        &self,
        action: String,
        _o: Options,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        self.note(format!("sync {action}"), &h);
        if action == "idle" {
            return Err(fdo::Error::AccessDenied("not authorized by polkit".into()));
        }
        Ok(())
    }

    fn add_device(&self, block: OwnedObjectPath, _o: Options, #[zbus(header)] h: Header<'_>) {
        self.note(format!("add {}", block.as_str()), &h);
    }

    fn remove_device(&self, block: OwnedObjectPath, _o: Options, #[zbus(header)] h: Header<'_>) {
        self.note(format!("remove {}", block.as_str()), &h);
    }
}

pub(super) struct FakeManager(pub Calls);

#[interface(name = "org.freedesktop.UDisks2.Manager")]
impl FakeManager {
    #[zbus(name = "MDRaidCreate")]
    fn md_raid_create(
        &self,
        blocks: Vec<OwnedObjectPath>,
        level: String,
        name: String,
        chunk: u64,
        _o: Options,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<OwnedObjectPath> {
        let devices: Vec<&str> = blocks.iter().map(|b| b.as_str()).collect();
        self.0.lock().unwrap().push((
            format!("create {level} {name} {chunk} {}", devices.join(",")),
            interactive(&h),
        ));
        Ok(OwnedObjectPath::try_from(ARRAY).unwrap())
    }
}
