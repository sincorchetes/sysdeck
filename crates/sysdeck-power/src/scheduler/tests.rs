use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-sched-{}-{}",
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

    /// A machine with scx_lavd in charge, started with `--autopower`, as process 1491.
    fn lavd() -> Self {
        let tree = Self::new();
        tree.put("sys/kernel/sched_ext/state", "enabled\n");
        tree.put("sys/kernel/sched_ext/switch_all", "1\n");
        tree.put("sys/kernel/sched_ext/nr_rejected", "3\n");
        tree.put(
            "sys/kernel/sched_ext/root/ops",
            "lavd_1.1.4_x86_64_unknown_linux_gnu\n",
        );
        tree.put("proc/1491/comm", "scx_lavd\n");
        tree.put(
            "proc/1491/cmdline",
            "/nix/store/x-scx_full/bin/scx_lavd\0--autopower\0",
        );
        tree.put("proc/2246/comm", "scx_enable_help\n");
        tree.put("proc/1/comm", "systemd\n");
        tree
    }

    fn read(&self) -> Option<Found> {
        read(&self.0.join("sys"), &self.0.join("proc"))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_scheduler_in_charge_is_named_with_its_program_and_how_it_was_started() {
    let found = Tree::lavd().read().unwrap();
    assert!(found.running);
    assert_eq!(found.name, "lavd_1.1.4_x86_64_unknown_linux_gnu");
    assert_eq!((found.switch_all, found.rejected), (Some(true), Some(3)));
    assert_eq!(
        (found.pid, found.args.as_deref()),
        (Some(1491), Some("--autopower"))
    );
}

#[test]
fn when_the_kernels_own_is_in_charge_nothing_else_is_looked_for() {
    let tree = Tree::lavd();
    tree.put("sys/kernel/sched_ext/state", "disabled\n");
    let found = tree.read().unwrap();
    assert!(!found.running);
    assert_eq!(
        (found.name.as_str(), found.pid, found.args.as_deref()),
        ("", None, None)
    );
}

#[test]
fn a_kernel_without_sched_ext_has_no_scheduler_to_show() {
    assert!(Tree::new().read().is_none());
}

#[test]
fn a_scheduler_whose_program_is_not_found_is_still_shown_without_it() {
    let tree = Tree::lavd();
    fs::remove_dir_all(tree.0.join("proc/1491")).unwrap();
    let found = tree.read().unwrap();
    assert!(found.running && found.pid.is_none() && found.args.is_none());
}

#[test]
fn a_program_that_only_looks_like_it_is_not_taken_and_the_lowest_pid_wins() {
    let tree = Tree::lavd();
    tree.put("proc/9/comm", "scx_lavdx\n");
    tree.put("proc/1600/comm", "scx_lavd\n");
    assert_eq!(tree.read().unwrap().pid, Some(1491));
}

#[test]
fn what_the_kernel_and_a_program_say_is_cleaned_and_cut() {
    let tree = Tree::lavd();
    tree.put(
        "sys/kernel/sched_ext/root/ops",
        &format!("lavd_\u{1b}[2J{}\n", "x".repeat(300)),
    );
    tree.put(
        "proc/1491/cmdline",
        &format!("scx_lavd\0--a\u{7}b\0{}\0", "y".repeat(500)),
    );
    let found = tree.read().unwrap();
    assert!(
        found.name.starts_with("lavd_?[2J") && found.name.chars().count() <= crate::model::MAX_TEXT
    );
    let args = found.args.unwrap();
    assert!(args.starts_with("--a?b ") && args.chars().count() <= crate::model::MAX_TEXT);
}

#[test]
fn a_program_with_no_arguments_has_none_to_show() {
    let tree = Tree::lavd();
    tree.put("proc/1491/cmdline", "scx_lavd\0");
    assert_eq!(tree.read().unwrap().args, None);
}
