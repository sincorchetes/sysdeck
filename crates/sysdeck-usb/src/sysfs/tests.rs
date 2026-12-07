use std::{fs, path::PathBuf};

use super::*;

fn temp_tree(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sysdeck-usb-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bus/usb/devices")).unwrap();
    root
}

fn put(root: &Path, rel: &str, content: &str) {
    let full = root.join("bus/usb/devices").join(rel);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, content).unwrap();
}

#[test]
fn reads_devices_collects_interface_classes_and_skips_interfaces_as_rows() {
    let root = temp_tree("basic");
    put(&root, "usb1/idVendor", "1d6b\n");
    put(&root, "usb1/idProduct", "0002\n");
    put(&root, "usb1/product", "xHCI Host Controller\n");
    put(&root, "usb1/bDeviceClass", "09\n");
    put(&root, "usb1/speed", "480\n");
    put(&root, "usb1/authorized", "1\n");

    put(&root, "1-2/idVendor", "04F2\n");
    put(&root, "1-2/idProduct", "B6D9\n");
    put(&root, "1-2/manufacturer", "Chicony\x1b[31m\n");
    put(&root, "1-2/product", "Integrated Camera\n");
    put(&root, "1-2/bDeviceClass", "ef\n");
    put(&root, "1-2/speed", "480\n");
    put(&root, "1-2/authorized", "0\n");
    put(&root, "1-2:1.0/bInterfaceClass", "0e\n");
    put(&root, "1-2:1.1/bInterfaceClass", "0e\n");

    // Malformed vendor id is dropped cleanly.
    put(&root, "1-9/idVendor", "nothex\n");
    put(&root, "1-9/idProduct", "0001\n");

    let list = read_usb(&root);
    let _ = fs::remove_dir_all(&root);
    assert_eq!(list.len(), 2);
    assert!(list[1].is_root_hub);
    assert_eq!(list[0].port, "1-2");
    assert_eq!(list[0].usb_id(), "04f2:b6d9");
    assert_eq!(list[0].vendor, "Chicony?[31m");
    assert!(!list[0].authorized);
    assert!(list[0].has_class(UsbClass::Camera));
}

#[test]
fn real_sysfs_if_present_reads_clean_hex_ids_without_panicking() {
    let real = read_usb(Path::new("/sys"));
    for dev in &real {
        assert_eq!(dev.usb_id().len(), 9);
        assert!(!dev.display_name().chars().any(char::is_control));
    }
}
