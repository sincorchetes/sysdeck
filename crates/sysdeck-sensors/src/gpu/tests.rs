use super::*;
use crate::tree::Tree;

#[test]
fn only_a_suspended_or_suspending_card_is_asleep() {
    let tree = Tree::new();
    tree.card("0000:03:00.0", "0x1002", "amdgpu", "card1");
    let gpu = detect(&tree.0).remove(0);
    assert!(!is_asleep(&tree.0, &gpu), "no file");
    for (status, asleep) in [
        ("suspended", true),
        ("suspending", true),
        ("active", false),
        ("resuming", false),
        ("unsupported", false),
        ("", false),
    ] {
        tree.put("bus/pci/devices/0000:03:00.0/power/runtime_status", status);
        assert_eq!(is_asleep(&tree.0, &gpu), asleep, "{status:?}");
    }
}

#[test]
fn a_display_controller_is_found_with_its_vendor_driver_and_card() {
    let tree = Tree::new();
    tree.card("0000:03:00.0", "0x1002", "amdgpu", "card1");
    let gpus = detect(&tree.0);
    assert_eq!(
        gpus,
        [Gpu {
            pci: "0000:03:00.0".into(),
            vendor: Vendor::Amd,
            driver: Some("amdgpu".into()),
            card: Some("card1".into()),
        }]
    );
    assert_eq!(gpus[0].label(), "AMD GPU 0000:03:00.0 (amdgpu)");
}

#[test]
fn other_devices_and_names_that_are_not_an_address_are_not_cards() {
    let tree = Tree::new();
    tree.put("bus/pci/devices/0000:00:1f.3/class", "0x040300\n");
    tree.put("bus/pci/devices/0000:00:1f.3/vendor", "0x8086\n");
    tree.put("bus/pci/devices/not-an-address/class", "0x030000\n");
    tree.put("bus/pci/devices/not-an-address/vendor", "0x8086\n");
    assert!(detect(&tree.0).is_empty());
}

#[test]
fn a_card_whose_driver_is_not_loaded_is_still_a_card_with_no_driver_and_no_files() {
    let tree = Tree::new();
    tree.put("bus/pci/devices/0000:01:00.0/class", "0x030200\n");
    tree.put("bus/pci/devices/0000:01:00.0/vendor", "0x10de\n");
    let gpu = &detect(&tree.0)[0];
    assert_eq!(
        (gpu.vendor, gpu.driver.as_deref(), gpu.card.as_deref()),
        (Vendor::Nvidia, None, None)
    );
    assert!(sensors(&tree.0, gpu).is_empty());
}

#[test]
fn the_cards_are_in_the_order_of_their_address_and_a_vendor_that_is_not_known_has_its_id() {
    let tree = Tree::new();
    tree.card("0000:0a:00.0", "0x1234", "x", "card2");
    tree.card("0000:03:00.0", "0x1002", "amdgpu", "card1");
    let pcis: Vec<String> = detect(&tree.0).into_iter().map(|g| g.pci).collect();
    assert_eq!(pcis, ["0000:03:00.0", "0000:0a:00.0"]);
    assert_eq!(Vendor::Other(0x1234).name(), "1234");
}

#[test]
fn what_amdgpu_says_is_read_busy_memory_clocks_and_the_share_of_vram_in_use() {
    let tree = Tree::new();
    tree.card("0000:03:00.0", "0x1002", "amdgpu", "card1");
    let device = "class/drm/card1/device";
    tree.put(&format!("{device}/gpu_busy_percent"), "42\n");
    tree.put(&format!("{device}/mem_busy_percent"), "10\n");
    tree.put(&format!("{device}/mem_info_vram_used"), "2147483648\n");
    tree.put(&format!("{device}/mem_info_vram_total"), "8589934592\n");
    tree.put(
        &format!("{device}/pp_dpm_sclk"),
        "0: 500Mhz\n1: 1800Mhz *\n2: 2400Mhz\n",
    );
    tree.put(&format!("{device}/pp_dpm_mclk"), "0: 96Mhz\n1: 1000Mhz *\n");
    let found = sensors(&tree.0, &detect(&tree.0)[0]);
    let value = |id: &str| found.iter().find(|s| s.id.ends_with(id)).map(|s| s.value);
    assert_eq!(value("/busy"), Some(42.0));
    assert_eq!(value("/mem_busy"), Some(10.0));
    assert_eq!(value("/vram"), Some(25.0));
    assert_eq!(value("/sclk"), Some(1800.0));
    assert_eq!(value("/mclk"), Some(1000.0));
}

#[test]
fn the_clock_of_an_intel_card_and_numbers_that_cannot_be_right() {
    let tree = Tree::new();
    tree.card("0000:00:02.0", "0x8086", "i915", "card0");
    tree.put("class/drm/card0/gt_cur_freq_mhz", "1100\n");
    tree.put("class/drm/card0/device/gpu_busy_percent", "400\n");
    tree.put("class/drm/card0/device/mem_info_vram_total", "0\n");
    tree.put("class/drm/card0/device/mem_info_vram_used", "5\n");
    let found = sensors(&tree.0, &detect(&tree.0)[0]);
    assert_eq!(
        found
            .iter()
            .find(|s| s.id.ends_with("gt_cur"))
            .unwrap()
            .value,
        1100.0
    );
    assert_eq!(
        found
            .iter()
            .find(|s| s.id.ends_with("/busy"))
            .unwrap()
            .value,
        100.0,
        "kept to 100"
    );
    assert!(
        found.iter().all(|s| !s.id.ends_with("vram")),
        "no total, no share"
    );
}

#[test]
fn only_the_clock_with_the_star_is_the_one_in_use() {
    let tree = Tree::new();
    tree.put("clk", "0: 500Mhz\n1: 900Mhz\n");
    assert_eq!(current_clock(&tree.0.join("clk")), None);
    tree.put("clk", "0: 500MHz *\n");
    assert_eq!(current_clock(&tree.0.join("clk")), Some(500.0));
}

#[test]
fn a_pci_address_is_four_digits_of_domain_bus_slot_and_function() {
    assert!(is_pci_address("0000:03:00.0"));
    for bad in [
        "",
        "03:00.0",
        "0000:03:00:0",
        "0000:0g:00.0",
        "0000:03:00.0\n",
        "../../x",
    ] {
        assert!(!is_pci_address(bad), "{bad:?}");
    }
}
