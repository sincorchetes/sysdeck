//! A card the driver has put to sleep is not read, so that it stays asleep.

use super::*;
use crate::tree::Tree;

const DISCRETE: &str = "0000:03:00.0";

/// A laptop: an integrated card and a discrete one whose power state is `status`.
fn laptop(status: &str) -> Tree {
    let tree = Tree::new();
    tree.card("0000:00:02.0", "0x8086", "i915", "card0");
    tree.put("class/drm/card0/gt_cur_freq_mhz", "350");
    tree.card(DISCRETE, "0x1002", "amdgpu", "card1");
    tree.put("class/drm/card1/device/gpu_busy_percent", "80");
    tree.hwmon_of("hwmon7", DISCRETE, "amdgpu");
    tree.put("class/hwmon/hwmon7/temp1_input", "50000");
    tree.hwmon_of("hwmon2", "0000:00:02.0", "i915");
    tree.put("class/hwmon/hwmon2/temp1_input", "40000");
    tree.put(
        &format!("bus/pci/devices/{DISCRETE}/power/runtime_status"),
        status,
    );
    tree
}

fn ids(snapshot: &Snapshot) -> Vec<&str> {
    snapshot.sensors.iter().map(|s| s.id.as_str()).collect()
}

#[test]
fn a_sleeping_discrete_card_is_not_read_and_is_said() {
    let snapshot = laptop("suspended\n").read();
    let ids = ids(&snapshot);
    assert!(
        !ids.iter()
            .any(|id| id.contains(DISCRETE) || id.starts_with("hwmon7"))
    );
    assert!(ids.contains(&"hwmon2/temp1") && ids.contains(&"gpu/0000:00:02.0/gt_cur"));
    assert_eq!(snapshot.sleeping, ["AMD GPU 0000:03:00.0 (amdgpu)"]);
}

#[test]
fn a_card_going_to_sleep_is_left_alone_too() {
    assert_eq!(laptop("suspending").read().sleeping.len(), 1);
}

#[test]
fn an_awake_card_or_one_that_cannot_sleep_is_read_as_always() {
    for status in ["active\n", "resuming\n", "unsupported\n", "garbage"] {
        let snapshot = laptop(status).read();
        assert!(snapshot.sleeping.is_empty(), "{status}");
        assert!(ids(&snapshot).contains(&"hwmon7/temp1"), "{status}");
        assert!(
            ids(&snapshot).contains(&"gpu/0000:03:00.0/busy"),
            "{status}"
        );
    }
    let no_file = laptop("active");
    std::fs::remove_file(
        no_file
            .0
            .join(format!("bus/pci/devices/{DISCRETE}/power/runtime_status")),
    )
    .unwrap();
    assert!(no_file.read().sleeping.is_empty());
}

struct Recording(std::sync::Mutex<Vec<Vec<String>>>);

impl Nvidia for Recording {
    fn read(&self, asleep: &[String]) -> Vec<crate::nvidia::Card> {
        self.0.lock().unwrap().push(asleep.to_vec());
        vec![]
    }
}

#[test]
fn the_nvidia_reader_is_told_which_cards_to_leave_alone() {
    let tree = laptop("suspended");
    let reader = Arc::new(Recording(Default::default()));
    Sysfs::with_nvidia(tree.0.clone(), reader.clone()).read();
    assert_eq!(*reader.0.lock().unwrap(), [vec![DISCRETE.to_owned()]]);
}
