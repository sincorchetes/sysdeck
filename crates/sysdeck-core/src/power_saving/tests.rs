use std::{fs, path::PathBuf};

use super::*;

/// A tree of `/sys` in a folder of its own, removed when it goes.
struct Tree(PathBuf);

impl Tree {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-saving-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn put(&self, path: &str, text: &str) {
        let full = self.0.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }

    fn usb(&self, name: &str, control: &str, interface_class: Option<&str>) {
        self.put(&format!("bus/usb/devices/{name}/power/control"), control);
        // An interface is listed beside the devices too, and has no `power/control` here.
        self.put(&format!("bus/usb/devices/{name}:1.0/bInterfaceClass"), "ff");
        if let Some(class) = interface_class {
            self.put(
                &format!("bus/usb/devices/{name}/{name}:1.0/bInterfaceClass"),
                class,
            );
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_names_are_the_ones_of_the_list_and_nothing_else() {
    for saving in Saving::ALL {
        assert_eq!(Saving::from_key(saving.key()), Some(saving));
    }
    for bad in ["", "usb", "USB-autosuspend", "usb-autosuspend\n", "../x"] {
        assert_eq!(Saving::from_key(bad), None, "{bad:?}");
    }
}

#[test]
fn keyboards_and_mice_are_left_awake_and_interfaces_are_not_devices() {
    let tree = Tree::new();
    tree.usb("1-1", "on\n", None);
    tree.usb("1-2", "on\n", Some("03"));
    tree.usb("1-3", "on\n", Some("0e"));
    let files = files(&tree.0, Saving::UsbAutosuspend);
    let names: Vec<_> = files
        .iter()
        .map(|f| f.parent().unwrap().parent().unwrap().file_name().unwrap())
        .collect();
    assert_eq!(names, ["1-1", "1-3"], "the webcam (0e) is a candidate");
}

#[test]
fn a_saving_is_on_off_or_mixed_by_what_every_file_says() {
    let tree = Tree::new();
    assert_eq!(state(&tree.0, Saving::UsbAutosuspend), None);
    tree.usb("1-1", "on\n", None);
    tree.usb("1-3", "on\n", None);
    assert_eq!(state(&tree.0, Saving::UsbAutosuspend), Some(State::Off));
    tree.put("bus/usb/devices/1-1/power/control", "auto\n");
    assert_eq!(state(&tree.0, Saving::UsbAutosuspend), Some(State::Mixed));
    tree.put("bus/usb/devices/1-3/power/control", "auto\n");
    assert_eq!(state(&tree.0, Saving::UsbAutosuspend), Some(State::On));
    tree.put("bus/usb/devices/1-3/power/control", "weird value\n");
    assert_eq!(state(&tree.0, Saving::UsbAutosuspend), Some(State::Mixed));
}

#[test]
fn the_sata_policy_of_every_host_is_read_and_a_host_without_it_is_left_out() {
    let tree = Tree::new();
    tree.put(
        "class/scsi_host/host0/link_power_management_policy",
        "max_performance\n",
    );
    tree.put(
        "class/scsi_host/host1/link_power_management_policy",
        "med_power_with_dipm\n",
    );
    tree.put("class/scsi_host/host2/proc_name", "usb-storage\n");
    assert_eq!(files(&tree.0, Saving::SataLinkPower).len(), 2);
    assert_eq!(state(&tree.0, Saving::SataLinkPower), Some(State::Mixed));
}

#[test]
fn what_is_written_for_each_state_is_fixed() {
    assert_eq!(Saving::UsbAutosuspend.value(true), "auto");
    assert_eq!(Saving::UsbAutosuspend.value(false), "on");
    assert_eq!(Saving::SataLinkPower.value(true), "med_power_with_dipm");
    assert_eq!(Saving::SataLinkPower.value(false), "max_performance");
}
