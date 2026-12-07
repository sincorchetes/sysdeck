//! The keys of the panel, as the help lists them.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_users"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("key_select")),
            Shortcut::new("Home/End", t!("key_ends")),
            Shortcut::new("n", t!("key_new")),
            Shortcut::new("g", t!("key_new_group")),
            Shortcut::new("m / Enter", t!("key_members")),
            Shortcut::new("x", t!("key_delete")),
            Shortcut::new("X", t!("key_delete_files")),
            Shortcut::new("#", t!("key_nixos")),
            Shortcut::new("Wheel", t!("key_wheel")),
        ],
    )]
}
