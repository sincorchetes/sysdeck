//! The keys the tab lists in the help.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("raid_keys"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("s", t!("key_start_stop")),
            Shortcut::new("c", t!("key_check")),
            Shortcut::new("a", t!("key_add")),
            Shortcut::new("r", t!("key_remove")),
            Shortcut::new("n", t!("key_new")),
            Shortcut::new("x", t!("key_delete")),
        ],
    )]
}
