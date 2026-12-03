use std::{fs, path::PathBuf};

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-charge-{}-{:?}",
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

    /// A battery with both files, as a ThinkPad has them.
    fn battery(&self, name: &str, threshold: &str, behaviour: &str) {
        self.put(&format!("class/power_supply/{name}/type"), "Battery\n");
        self.put(
            &format!("class/power_supply/{name}/charge_control_end_threshold"),
            threshold,
        );
        self.put(
            &format!("class/power_supply/{name}/charge_behaviour"),
            behaviour,
        );
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const BOTH: &str = "[auto] inhibit-charge force-discharge\n";

#[test]
fn the_names_are_the_ones_of_the_list_and_nothing_else() {
    for mode in Mode::ALL {
        assert_eq!(Mode::from_key(mode.key()), Some(mode));
    }
    for bad in ["", "80", "Full", "bypass\n", "force-discharge", "../x"] {
        assert_eq!(Mode::from_key(bad), None, "{bad:?}");
    }
}

#[test]
fn a_machine_that_cannot_control_the_charge_offers_nothing() {
    let tree = Tree::new();
    assert!(offered(&tree.0).is_empty());
    tree.put("class/power_supply/BAT0/type", "Battery\n");
    tree.put("class/power_supply/AC/type", "Mains\n");
    assert!(offered(&tree.0).is_empty());
    assert_eq!(active(&tree.0), None);
    assert!(plan(&tree.0, Mode::Full).is_empty());
}

#[test]
fn what_each_mode_writes_is_fixed() {
    let tree = Tree::new();
    tree.battery("BAT0", "100\n", BOTH);
    let path = |f: &str| tree.0.join(format!("class/power_supply/BAT0/{f}"));
    assert_eq!(
        plan(&tree.0, Mode::Limit80),
        [
            (path("charge_control_end_threshold"), "80"),
            (path("charge_behaviour"), "auto")
        ]
    );
    assert_eq!(
        plan(&tree.0, Mode::Full),
        [
            (path("charge_control_end_threshold"), "100"),
            (path("charge_behaviour"), "auto")
        ]
    );
    assert_eq!(
        plan(&tree.0, Mode::Bypass),
        [(path("charge_behaviour"), "inhibit-charge")]
    );
}

#[test]
fn a_mode_is_offered_only_when_a_file_can_do_it() {
    let tree = Tree::new();
    tree.put("class/power_supply/BAT0/type", "Battery\n");
    tree.put(
        "class/power_supply/BAT0/charge_control_end_threshold",
        "100\n",
    );
    assert_eq!(offered(&tree.0), [Mode::Full, Mode::Limit80]);
    let tree = Tree::new();
    tree.put("class/power_supply/BAT0/type", "Battery\n");
    tree.put(
        "class/power_supply/BAT0/charge_behaviour",
        "[auto] inhibit-charge\n",
    );
    assert_eq!(offered(&tree.0), [Mode::Full, Mode::Bypass]);
    // A driver that cannot inhibit charging is not asked to.
    let tree = Tree::new();
    tree.battery("BAT0", "100\n", "[auto] force-discharge\n");
    assert_eq!(offered(&tree.0), [Mode::Full, Mode::Limit80]);
    assert!(plan(&tree.0, Mode::Bypass).is_empty());
}

#[test]
fn the_mode_in_use_is_told_from_what_is_set() {
    let tree = Tree::new();
    tree.battery("BAT0", "100\n", BOTH);
    assert_eq!(active(&tree.0), Some(Mode::Full));
    tree.put(
        "class/power_supply/BAT0/charge_control_end_threshold",
        "80\n",
    );
    assert_eq!(active(&tree.0), Some(Mode::Limit80));
    tree.put(
        "class/power_supply/BAT0/charge_control_end_threshold",
        "70\n",
    );
    assert_eq!(active(&tree.0), None, "a value that is no mode");
    tree.put(
        "class/power_supply/BAT0/charge_behaviour",
        "auto [inhibit-charge] force-discharge\n",
    );
    assert_eq!(active(&tree.0), Some(Mode::Bypass));
    tree.put(
        "class/power_supply/BAT0/charge_behaviour",
        "auto inhibit-charge [force-discharge]\n",
    );
    assert_eq!(active(&tree.0), None, "draining the battery is no mode");
}

#[test]
fn two_batteries_must_agree_and_each_is_written() {
    let tree = Tree::new();
    tree.battery("BAT0", "80\n", BOTH);
    tree.battery("BAT1", "100\n", BOTH);
    assert_eq!(active(&tree.0), None);
    assert_eq!(plan(&tree.0, Mode::Limit80).len(), 4);
    tree.put(
        "class/power_supply/BAT1/charge_control_end_threshold",
        "80\n",
    );
    assert_eq!(active(&tree.0), Some(Mode::Limit80));
}

#[test]
fn what_the_kernel_says_that_is_not_a_word_is_ignored() {
    let tree = Tree::new();
    tree.battery("BAT0", "garbage\n", "[auto] inhibit-charge\n");
    assert_eq!(active(&tree.0), None);
    tree.put("class/power_supply/BAT0/charge_behaviour", "[au\u{1b}to]\n");
    assert!(offered(&tree.0).contains(&Mode::Limit80));
    assert!(!offered(&tree.0).contains(&Mode::Bypass));
    assert_eq!(
        tree.read("class/power_supply/BAT0/charge_control_end_threshold"),
        "garbage\n"
    );
}
