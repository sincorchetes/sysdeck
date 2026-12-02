//! A tree laid out like `/sys`, in a folder of its own that is taken away when the test ends.

use std::{
    fs,
    os::unix::fs::symlink,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use crate::{
    model::Snapshot,
    sysfs::{Source, Sysfs},
};

pub struct Tree(pub PathBuf);

impl Tree {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-sensors-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    pub fn put(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// A link at `path` that points to `target`, as `/sys` has between its trees.
    pub fn link(&self, path: &str, target: &str) {
        let link = self.0.join(path);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(target, link).unwrap();
    }

    /// A card on the PCI bus with its driver, and the `cardN` the driver made for it.
    pub fn card(&self, pci: &str, vendor: &str, driver: &str, card: &str) {
        fs::create_dir_all(self.0.join(format!("devices/pci0000:00/{pci}"))).unwrap();
        self.put(&format!("bus/pci/devices/{pci}/class"), "0x030000\n");
        self.put(
            &format!("bus/pci/devices/{pci}/vendor"),
            &format!("{vendor}\n"),
        );
        self.link(
            &format!("bus/pci/devices/{pci}/driver"),
            &format!("../../../../bus/pci/drivers/{driver}"),
        );
        self.link(
            &format!("class/drm/{card}/device"),
            &format!("../../../devices/pci0000:00/{pci}"),
        );
    }

    /// An hwmon chip that belongs to the PCI device `pci`.
    pub fn hwmon_of(&self, hwmon: &str, pci: &str, name: &str) {
        self.put(&format!("class/hwmon/{hwmon}/name"), &format!("{name}\n"));
        self.link(
            &format!("class/hwmon/{hwmon}/device"),
            &format!("../../../devices/pci0000:00/{pci}"),
        );
    }

    pub fn read(&self) -> Snapshot {
        Sysfs::at(self.0.clone()).read()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
