use std::{
    fs,
    os::unix::fs::symlink,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

pub(super) struct Tree(pub(super) PathBuf);

impl Tree {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-gpu-select-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    /// A PCI device of this class and vendor, with this driver (none if empty).
    pub(super) fn device(
        &self,
        pci: &str,
        class: &str,
        vendor: &str,
        driver: &str,
        boot_vga: bool,
    ) {
        let dir = self.0.join("bus/pci/devices").join(pci);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("class"), format!("{class}\n")).unwrap();
        fs::write(dir.join("vendor"), format!("{vendor}\n")).unwrap();
        if boot_vga {
            fs::write(dir.join("boot_vga"), "1\n").unwrap();
        }
        if !driver.is_empty() {
            symlink(
                format!("../../../bus/pci/drivers/{driver}"),
                dir.join("driver"),
            )
            .unwrap();
        }
    }

    /// The desktop of the user: NVIDIA first, and an AMD card kept for a virtual machine.
    pub(super) fn desktop() -> Self {
        let tree = Self::new();
        tree.device("0000:01:00.0", "0x030000", "0x10de", "nvidia", true);
        tree.device("0000:73:00.0", "0x030000", "0x1002", "vfio-pci", false);
        tree.device("0000:01:00.1", "0x040300", "0x10de", "snd_hda_intel", false);
        tree
    }

    fn pcis(&self) -> Vec<String> {
        detect(&self.0).into_iter().map(|c| c.pci).collect()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_cards_with_a_graphics_driver_are_offered() {
    let tree = Tree::desktop();
    assert_eq!(
        tree.pcis(),
        ["0000:01:00.0"],
        "no vfio card, no audio device"
    );
    let card = &detect(&tree.0)[0];
    assert_eq!(
        (card.vendor.as_str(), card.driver, card.primary),
        ("NVIDIA", Driver::Nvidia, true)
    );
}

#[test]
fn a_card_returned_by_vfio_is_offered_with_the_driver_it_has_then() {
    let tree = Tree::desktop();
    let dir = tree.0.join("bus/pci/devices/0000:73:00.0");
    fs::remove_file(dir.join("driver")).unwrap();
    symlink("../../../bus/pci/drivers/amdgpu", dir.join("driver")).unwrap();
    let cards = detect(&tree.0);
    assert_eq!(tree.pcis(), ["0000:01:00.0", "0000:73:00.0"]);
    assert_eq!(
        (
            cards[1].driver,
            cards[1].primary,
            cards[1].driver_name.as_str()
        ),
        (Driver::Mesa, false, "amdgpu")
    );
}

#[test]
fn a_mesa_card_is_chosen_by_its_place_and_openglvnd_is_pointed_at_mesa_beside_nvidia() {
    let tree = Tree::desktop();
    let amd = tree.0.join("bus/pci/devices/0000:73:00.0");
    fs::remove_file(amd.join("driver")).unwrap();
    symlink("../../../bus/pci/drivers/amdgpu", amd.join("driver")).unwrap();
    assert_eq!(
        environment_for(&tree.0, &[], "0000:73:00.0").unwrap(),
        [
            "DRI_PRIME=pci-0000_73_00_0",
            "__GLX_VENDOR_LIBRARY_NAME=mesa"
        ]
    );
}

#[test]
fn without_nvidia_a_mesa_card_needs_only_its_place() {
    let tree = Tree::new();
    tree.device("0000:00:02.0", "0x030000", "0x8086", "xe", true);
    tree.device("0000:03:00.0", "0x038000", "0x1002", "amdgpu", false);
    assert_eq!(
        environment_for(&tree.0, &[], "0000:03:00.0").unwrap(),
        ["DRI_PRIME=pci-0000_03_00_0"]
    );
}

#[test]
fn nvidia_is_chosen_with_its_offload_variables() {
    let tree = Tree::desktop();
    assert_eq!(
        environment_for(&tree.0, &[], "0000:01:00.0").unwrap(),
        [
            "__NV_PRIME_RENDER_OFFLOAD=1",
            "__GLX_VENDOR_LIBRARY_NAME=nvidia",
            "__VK_LAYER_NV_optimus=NVIDIA_only"
        ]
    );
}

#[test]
fn a_card_that_is_gone_or_a_name_that_is_not_an_address_gets_nothing() {
    let tree = Tree::desktop();
    assert_eq!(
        environment_for(&tree.0, &[], "0000:73:00.0"),
        None,
        "on vfio"
    );
    assert_eq!(
        environment_for(&tree.0, &[], "0000:09:00.0"),
        None,
        "not there"
    );
    for bad in [
        "",
        "FOO=bar",
        "0000:01:00.0 ",
        "../0000:01:00.0",
        "0000:01:00:0",
    ] {
        assert_eq!(environment_for(&tree.0, &[], bad), None, "{bad:?}");
    }
    assert_eq!(detect(Path::new("/nonexistent")), vec![]);
}

#[test]
fn the_cards_offered_are_bounded_and_ordered_by_address() {
    let tree = Tree::new();
    for n in (0..12).rev() {
        tree.device(
            &format!("0000:{n:02x}:00.0"),
            "0x030000",
            "0x1002",
            "amdgpu",
            false,
        );
    }
    let pcis = tree.pcis();
    assert_eq!(pcis.len(), MAX_CHOICES);
    assert!(pcis.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn what_is_unknown_in_the_files_is_left_out() {
    let tree = Tree::new();
    tree.device("0000:04:00.0", "garbage", "0x10de", "nvidia", false);
    tree.device("0000:05:00.0", "0x030000", "0x10de", "somethingelse", false);
    assert!(tree.pcis().is_empty());
}

#[test]
fn the_variables_that_are_made_here_are_safe_to_write_in_front_of_a_command() {
    let tree = Tree::desktop();
    let nvidia = environment_for(&tree.0, &[], "0000:01:00.0").unwrap();
    assert_eq!(
        shell_prefix(&nvidia).unwrap(),
        "__NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia __VK_LAYER_NV_optimus=NVIDIA_only "
    );
    let mesa = vec!["DRI_PRIME=pci-0000_73_00_0".to_owned()];
    assert_eq!(shell_prefix(&mesa).unwrap(), "DRI_PRIME=pci-0000_73_00_0 ");
    assert_eq!(shell_prefix(&[]).unwrap(), "");
}

#[test]
fn anything_a_shell_could_read_as_more_than_a_word_is_refused() {
    for bad in [
        "A=b c", "A=$(x)", "A=`x`", "A=b;c", "A='b'", "A=b&", "A=\n", "A=a|b", "=b", "1A=b",
        "A B=c", "noequals", "A=*",
    ] {
        assert_eq!(
            shell_prefix(&["OK=1".to_owned(), bad.to_owned()]),
            None,
            "{bad:?}"
        );
    }
}

#[test]
fn a_pci_address_has_each_of_its_three_separators_in_its_place() {
    assert!(is_pci_address("0000:01:00.0"));
    for bad in [
        "0000a01:00.0",
        "0000:01a00.0",
        "0000:01:00a0",
        "0000:01:00.",
        "0000:01:00.00",
        "",
    ] {
        assert!(!is_pci_address(bad), "{bad}");
    }
}
