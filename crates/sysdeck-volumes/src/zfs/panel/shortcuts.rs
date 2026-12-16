//! The keys the tab lists in the help.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("zfs_keys"),
        vec![
            Shortcut::new("j/k", t!("zfs_key_select")),
            Shortcut::new("n", t!("zfs_key_new")),
            Shortcut::new("r", t!("zfs_key_refresh")),
            Shortcut::new("s", t!("zfs_key_scrub")),
            Shortcut::new("e", t!("zfs_key_export")),
            Shortcut::new("d", t!("zfs_key_dataset")),
            Shortcut::new("t", t!("zfs_key_snapshot")),
            Shortcut::new("p", t!("zfs_key_property")),
            Shortcut::new("l", t!("zfs_key_load")),
            Shortcut::new("u", t!("zfs_key_unload")),
            Shortcut::new("x", t!("zfs_key_destroy")),
        ],
    )]
}
