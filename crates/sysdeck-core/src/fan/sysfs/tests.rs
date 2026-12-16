use std::{
    fs,
    os::unix::fs::symlink,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-fan-{}-{}",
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

    /// A chip with two fans, the second one by hand.
    fn chip() -> Self {
        let tree = Self::new();
        tree.put("class/hwmon/hwmon3/name", "nct6775\n");
        symlink(
            "../../../devices/platform/nct6775.656",
            tree.0.join("class/hwmon/hwmon3/device"),
        )
        .unwrap();
        for (n, enable, pwm) in [(1, "5", "128"), (2, "1", "255")] {
            tree.put(&format!("class/hwmon/hwmon3/pwm{n}"), pwm);
            tree.put(&format!("class/hwmon/hwmon3/pwm{n}_enable"), enable);
            tree.put(
                &format!("class/hwmon/hwmon3/fan{n}_input"),
                &format!("{}\n", 900 * n),
            );
        }
        tree
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_fans_are_named_by_chip_and_place_and_say_what_they_do() {
    let tree = Tree::chip();
    let found = fans(&tree.0, &[]);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].id, "nct6775:nct6775.656:1");
    assert_eq!(
        (found[0].rpm, found[0].enable, found[0].percent),
        (Some(900), Some(5), Some(50))
    );
    assert!(found[1].by_hand() && found[1].percent == Some(100));
}

#[test]
fn a_pwm_with_no_enable_beside_it_is_not_a_fan_one_can_control() {
    let tree = Tree::new();
    tree.put("class/hwmon/hwmon0/name", "x");
    tree.put("class/hwmon/hwmon0/pwm1", "100");
    tree.put("class/hwmon/hwmon0/fan1_input", "800");
    assert!(fans(&tree.0, &[]).is_empty());
}

#[test]
fn the_controls_are_found_again_by_id_and_nothing_else_is_ever_a_path() {
    let tree = Tree::chip();
    let controls = controls(&tree.0, "nct6775:nct6775.656:2").unwrap();
    assert!(
        controls.pwm.ends_with("hwmon3/pwm2") && controls.enable.ends_with("hwmon3/pwm2_enable")
    );
    for bad in [
        "",
        "../hwmon3/pwm1",
        "nct6775:nct6775.656:9",
        "/etc/passwd",
        "nct6775:nct6775.656:1\n",
    ] {
        assert!(super::controls(&tree.0, bad).is_none(), "{bad:?}");
    }
}

#[test]
fn the_hottest_reading_is_found_and_a_probe_that_says_nonsense_is_not_one() {
    let tree = Tree::new();
    tree.put("class/hwmon/hwmon0/temp1_input", "61000");
    tree.put("class/hwmon/hwmon1/temp1_input", "72500");
    tree.put("class/hwmon/hwmon1/temp2_input", "255000");
    assert_eq!(hottest(&tree.0), Some(72.5));
    assert_eq!(hottest(&Tree::new().0), None);
}

#[test]
fn the_fans_of_a_place_that_is_asleep_are_not_read() {
    let tree = Tree::chip();
    assert!(fans(&tree.0, &["nct6775.656".to_owned()]).is_empty());
    assert_eq!(fans(&tree.0, &["other".to_owned()]).len(), 2);
}

#[test]
fn a_machine_without_hwmon_has_no_fans() {
    assert!(fans(&Tree::new().0, &[]).is_empty());
}

#[test]
fn a_fan_says_which_chip_folder_and_number_it_is_so_its_speed_sensor_can_be_told() {
    let tree = Tree::chip();
    let found = fans(&tree.0, &[]);
    assert_eq!((found[0].hwmon.as_str(), found[0].index), ("hwmon3", 1));
    assert_eq!((found[1].hwmon.as_str(), found[1].index), ("hwmon3", 2));
}
