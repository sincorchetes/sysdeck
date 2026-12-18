use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

use super::*;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fake `/sys` and `/run/udev` in a folder of the temporary directory, removed on drop.
struct Tree {
    dir: PathBuf,
}

impl Tree {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-usb-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(dir.join("sys/bus/usb/devices")).unwrap();
        fs::create_dir_all(dir.join("udev/data")).unwrap();
        Self { dir }
    }

    fn roots(&self) -> Roots {
        Roots {
            sys: self.dir.join("sys"),
            udev: self.dir.join("udev"),
        }
    }

    fn write(&self, name: &str, file: &str, content: impl AsRef<[u8]>) {
        let folder = self.dir.join("sys/bus/usb/devices").join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(file), content).unwrap();
    }

    /// A device with the files that make it listable.
    fn device(&self, name: &str, ids: (&str, &str), position: (u32, u32)) {
        self.write(name, "idVendor", format!("{}\n", ids.0));
        self.write(name, "idProduct", format!("{}\n", ids.1));
        self.write(name, "busnum", format!("{}\n", position.0));
        self.write(name, "devnum", format!("{}\n", position.1));
    }

    fn interface(&self, name: &str, class: &str) {
        self.write(name, "bInterfaceClass", format!("{class}\n"));
    }

    fn udev(&self, minor: u32, text: &str) {
        fs::write(self.dir.join(format!("udev/data/c189:{minor}")), text).unwrap();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn hp(tree: &Tree) {
    tree.device("1-4", ("03f0", "012a"), (1, 6));
    tree.write("1-4", "manufacturer", "HP\n");
    tree.write("1-4", "product", "LaserJet 1020\n");
    tree.write("1-4", "serial", "ABC123\n");
    tree.interface("1-4:1.0", "07");
    tree.write(
        "1-4:1.0",
        "ieee1284_id",
        "MFG:HP;MDL:LaserJet 1020;CMD:ACL;\n",
    );
}

#[test]
fn a_printer_with_everything_gives_every_field() {
    let tree = Tree::new();
    hp(&tree);
    let found = scan(&tree.roots());
    assert_eq!(found.len(), 1);
    let printer = &found[0];
    assert_eq!((printer.vendor_id, printer.product_id), (0x03f0, 0x012a));
    assert_eq!(printer.manufacturer.as_ref().unwrap().as_str(), "HP");
    assert_eq!(printer.product.as_ref().unwrap().as_str(), "LaserJet 1020");
    assert_eq!(printer.serial.as_ref().unwrap().as_str(), "ABC123");
    assert_eq!(
        printer.device_id.as_ref().unwrap().as_str(),
        "MFG:HP;MDL:LaserJet 1020;CMD:ACL;"
    );
    assert_eq!(printer.bus_path.as_deref(), Some("/dev/bus/usb/001/006"));
    assert_eq!(printer.sysfs, "1-4");
}

#[test]
fn only_the_missing_fields_are_empty_and_the_device_is_still_there() {
    let tree = Tree::new();
    tree.device("2-1", ("04a9", "1736"), (2, 3));
    tree.interface("2-1:1.0", "07");
    let found = scan(&tree.roots());
    assert_eq!(found.len(), 1);
    let printer = &found[0];
    assert!(printer.manufacturer.is_none() && printer.product.is_none());
    assert!(printer.serial.is_none() && printer.device_id.is_none());
    assert_eq!(printer.bus_path.as_deref(), Some("/dev/bus/usb/002/003"));
}

#[test]
fn the_database_of_udev_fills_what_sysfs_does_not_say_and_never_overrides_it() {
    let tree = Tree::new();
    tree.device("1-2", ("04a9", "1736"), (1, 3));
    tree.interface("1-2:1.0", "07");
    tree.write("1-2", "manufacturer", "Canon\n");
    tree.udev(
        2,
        "S:bus/usb/001/003\nE:ID_VENDOR_FROM_DATABASE=Canon, Inc.\nE:ID_MODEL_FROM_DATABASE=PIXMA\nE:ID_SERIAL_SHORT=XYZ\nE:OTHER=no\nnot a property\n",
    );
    let printer = &scan(&tree.roots())[0];
    assert_eq!(
        printer.manufacturer.as_ref().unwrap().as_str(),
        "Canon",
        "sysfs wins"
    );
    assert_eq!(printer.product.as_ref().unwrap().as_str(), "PIXMA");
    assert_eq!(printer.serial.as_ref().unwrap().as_str(), "XYZ");
}

#[test]
fn the_udev_file_of_a_device_is_found_by_bus_and_device_number() {
    let tree = Tree::new();
    tree.device("3-2", ("1111", "2222"), (3, 5));
    tree.interface("3-2:1.0", "07");
    tree.udev(2 * 128 + 4, "E:ID_MODEL_FROM_DATABASE=Right\n");
    tree.udev(2 * 128 + 5, "E:ID_MODEL_FROM_DATABASE=Wrong\n");
    tree.udev(3 * 128 + 4, "E:ID_MODEL_FROM_DATABASE=Wrong\n");
    assert_eq!(
        scan(&tree.roots())[0].product.as_ref().unwrap().as_str(),
        "Right"
    );
}

#[test]
fn what_is_not_a_printer_is_not_listed() {
    let tree = Tree::new();
    tree.device("1-1", ("046d", "c077"), (1, 2));
    tree.interface("1-1:1.0", "03");
    tree.device("1-3", ("0781", "5567"), (1, 4));
    tree.interface("1-3:1.0", "08");
    tree.device("1-5", ("1d6b", "0002"), (1, 1));
    assert!(scan(&tree.roots()).is_empty());
}

#[test]
fn a_device_with_a_printer_interface_among_others_is_one_printer_with_the_id_of_the_first() {
    let tree = Tree::new();
    tree.device("1-7", ("04b8", "0005"), (1, 8));
    tree.interface("1-7:1.0", "07");
    tree.interface("1-7:1.1", "07");
    tree.interface("1-7:1.2", "08");
    tree.write("1-7:1.1", "ieee1284_id", "MFG:EPSON;MDL:L3150;\n");
    let found = scan(&tree.roots());
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].device_id.as_ref().unwrap().as_str(),
        "MFG:EPSON;MDL:L3150;"
    );
}

#[test]
fn a_device_without_readable_ids_is_dropped() {
    let tree = Tree::new();
    tree.device("1-1", ("zzzz", "0001"), (1, 2));
    tree.interface("1-1:1.0", "07");
    tree.device("1-2", ("0001", "12345"), (1, 3));
    tree.interface("1-2:1.0", "07");
    tree.write("1-3", "idVendor", "0001\n");
    tree.interface("1-3:1.0", "07");
    assert!(scan(&tree.roots()).is_empty());
}

#[test]
fn an_interface_class_is_read_as_hex_and_a_bad_one_is_not_a_printer() {
    let tree = Tree::new();
    for (device, class) in [
        ("1-1", "7"),
        ("1-2", "07"),
        ("1-3", "zz"),
        ("1-4", ""),
        ("1-5", "17"),
    ] {
        tree.device(device, ("0001", "0001"), (1, 2));
        tree.interface(&format!("{device}:1.0"), class);
    }
    let names: Vec<_> = scan(&tree.roots()).into_iter().map(|p| p.sysfs).collect();
    assert_eq!(names, ["1-1", "1-2"]);
}

#[test]
fn bus_paths_need_numbers_that_fit_three_digits() {
    assert_eq!(bus_path((1, 4)).as_deref(), Some("/dev/bus/usb/001/004"));
    assert_eq!(
        bus_path((999, 999)).as_deref(),
        Some("/dev/bus/usb/999/999")
    );
    assert_eq!(bus_path((1000, 1)), None);
    assert_eq!(bus_path((1, 1000)), None);
}

#[test]
fn a_missing_tree_is_no_printers_and_not_a_failure() {
    let roots = Roots {
        sys: "/nonexistent/sysdeck/sys".into(),
        udev: "/nonexistent/sysdeck/udev".into(),
    };
    assert!(scan(&roots).is_empty());
}

#[test]
fn the_system_roots_are_the_real_ones() {
    let roots = Roots::system();
    assert_eq!(roots.sys, PathBuf::from("/sys"));
    assert_eq!(roots.udev, PathBuf::from("/run/udev"));
}

mod bounds;
