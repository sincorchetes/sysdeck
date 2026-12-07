//! Keyboard shortcuts shown in the help modal.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_disks"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("key_select")),
            Shortcut::new("Home/End", t!("key_ends")),
            Shortcut::new("m / u / Enter", t!("key_mount")),
            Shortcut::new("l", t!("key_luks")),
            Shortcut::new("n", t!("key_new_part")),
            Shortcut::new("F", t!("key_format")),
            Shortcut::new("z", t!("key_resize")),
            Shortcut::new("t", t!("key_table")),
            Shortcut::new("x", t!("key_delete")),
            Shortcut::new("p", t!("key_eject")),
            Shortcut::new("S", t!("key_smart")),
            Shortcut::new("#", t!("key_nixos")),
            Shortcut::new("Wheel", t!("key_wheel")),
        ],
    )]
}
