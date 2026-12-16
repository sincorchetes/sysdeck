//! The keys the tab lists in the help.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("btrfs_keys"),
        vec![
            Shortcut::new("j/k", t!("btrfs_key_select")),
            Shortcut::new("n", t!("btrfs_key_new")),
            Shortcut::new("a", t!("btrfs_key_add")),
            Shortcut::new("r", t!("btrfs_key_remove")),
            Shortcut::new("v", t!("btrfs_key_subvolume")),
            Shortcut::new("l", t!("btrfs_key_label")),
            Shortcut::new("p", t!("btrfs_key_snapshot")),
            Shortcut::new("x", t!("btrfs_key_delete")),
        ],
    )]
}
