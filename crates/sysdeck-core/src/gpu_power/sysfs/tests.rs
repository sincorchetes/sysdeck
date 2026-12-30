use std::{
    os::unix::fs::symlink,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-gpucap-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn put(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// A card on the bus with an hwmon chip that has a power limit, as amdgpu gives.
    fn amd() -> Self {
        let tree = Self::new();
        tree.put("bus/pci/devices/0000:03:00.0/class", "0x030000\n");
        tree.chip("hwmon7", "0000:03:00.0");
        tree
    }

    fn chip(&self, hwmon: &str, pci: &str) {
        fs::create_dir_all(self.0.join(format!("devices/pci0000:00/{pci}"))).unwrap();
        let dir = format!("class/hwmon/{hwmon}");
        self.put(&format!("{dir}/name"), "amdgpu\n");
        symlink(
            format!("../../../devices/pci0000:00/{pci}"),
            self.0.join(format!("{dir}/device")),
        )
        .unwrap();
        for (file, microwatts) in [
            ("power1_cap", 200),
            ("power1_cap_min", 100),
            ("power1_cap_max", 250),
            ("power1_cap_default", 220),
        ] {
            self.put(
                &format!("{dir}/{file}"),
                &format!("{}\n", microwatts * 1_000_000),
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
fn a_card_says_its_limit_what_the_chip_supports_and_its_default() {
    let found = cards(&Tree::amd().0, &[]);
    assert_eq!(
        found,
        [Card {
            id: "0000:03:00.0".into(),
            hwmon: "hwmon7".into(),
            current: Some(200),
            min: 100,
            max: 250,
            default: Some(220)
        }]
    );
}

#[test]
fn the_card_and_the_file_to_write_are_found_again_by_id_and_nothing_else_is_ever_a_path() {
    let tree = Tree::amd();
    let (card, file) = card(&tree.0, "0000:03:00.0").unwrap();
    assert_eq!(card.max, 250);
    assert!(file.ends_with("hwmon7/power1_cap"));
    for bad in ["", "../hwmon7", "0000:03:00.1", "/etc/passwd", "hwmon7"] {
        assert!(super::card(&tree.0, bad).is_none(), "{bad:?}");
    }
}

#[test]
fn a_chip_that_is_not_a_display_card_or_gives_no_range_is_not_offered() {
    let tree = Tree::new();
    tree.put("bus/pci/devices/0000:00:1f.3/class", "0x040300\n");
    tree.chip("hwmon1", "0000:00:1f.3");
    assert!(cards(&tree.0, &[]).is_empty(), "an audio device");
    let no_range = Tree::amd();
    fs::remove_file(no_range.0.join("class/hwmon/hwmon7/power1_cap_min")).unwrap();
    assert!(cards(&no_range.0, &[]).is_empty());
    let backwards = Tree::amd();
    backwards.put("class/hwmon/hwmon7/power1_cap_min", "300000000\n");
    assert!(
        cards(&backwards.0, &[]).is_empty(),
        "the least is above the most"
    );
    let zero = Tree::amd();
    zero.put("class/hwmon/hwmon7/power1_cap_min", "0\n");
    assert!(
        cards(&zero.0, &[]).is_empty(),
        "a limit of nothing is not a limit"
    );
}

#[test]
fn two_cards_are_told_apart_by_their_address_and_a_card_without_a_default_is_still_one() {
    let tree = Tree::amd();
    tree.put("bus/pci/devices/0000:0a:00.0/class", "0x038000\n");
    tree.chip("hwmon8", "0000:0a:00.0");
    fs::remove_file(tree.0.join("class/hwmon/hwmon8/power1_cap_default")).unwrap();
    let found = cards(&tree.0, &[]);
    assert_eq!(
        found.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["0000:03:00.0", "0000:0a:00.0"]
    );
    assert_eq!(found[1].default, None);
}

#[test]
fn a_card_that_is_asleep_is_not_read_and_the_others_are() {
    let tree = Tree::amd();
    assert!(cards(&tree.0, &["0000:03:00.0".to_owned()]).is_empty());
    assert_eq!(cards(&tree.0, &["0000:09:00.0".to_owned()]).len(), 1);
}

#[test]
fn a_machine_without_hwmon_has_no_cards() {
    assert!(cards(&Tree::new().0, &[]).is_empty());
}

#[test]
fn a_card_that_its_driver_put_to_sleep_is_not_read_nor_found_to_be_written() {
    let tree = Tree::amd();
    let status = "bus/pci/devices/0000:03:00.0/power/runtime_status";
    for awake in ["active\n", "unsupported\n", "resuming\n"] {
        tree.put(status, awake);
        assert_eq!(cards(&tree.0, &[]).len(), 1, "{awake}");
        assert!(card(&tree.0, "0000:03:00.0").is_some(), "{awake}");
    }
    for asleep in ["suspended\n", "suspending\n"] {
        tree.put(status, asleep);
        assert!(cards(&tree.0, &[]).is_empty(), "{asleep}");
        assert!(card(&tree.0, "0000:03:00.0").is_none(), "{asleep}");
    }
}
