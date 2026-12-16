//! The keys the tab lists in the help.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("lvm_keys"),
        vec![
            Shortcut::new("j/k", t!("lvm_key_select")),
            Shortcut::new("n", t!("lvm_key_new_group")),
            Shortcut::new("a", t!("lvm_key_add_device")),
            Shortcut::new("v", t!("lvm_key_new_volume")),
            Shortcut::new("s", t!("lvm_key_activate")),
            Shortcut::new("z", t!("lvm_key_grow")),
            Shortcut::new("p", t!("lvm_key_snapshot")),
            Shortcut::new("m", t!("lvm_key_empty")),
            Shortcut::new("r", t!("lvm_key_remove")),
            Shortcut::new("x", t!("lvm_key_delete")),
        ],
    )]
}
