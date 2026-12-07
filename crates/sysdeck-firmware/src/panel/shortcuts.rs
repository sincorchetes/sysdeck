//! Help shortcut groups for the Firmware panel.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_firmware"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("key_select")),
            Shortcut::new("Home/End", t!("key_ends")),
            Shortcut::new("U / Enter", t!("key_upgrade")),
            Shortcut::new("r", t!("key_refresh")),
            Shortcut::new("f", t!("key_file")),
            Shortcut::new("a", t!("key_activate")),
            Shortcut::new("u", t!("key_unlock")),
            Shortcut::new("v", t!("key_verify")),
            Shortcut::new("c", t!("key_clear")),
            Shortcut::new("#", t!("key_nixos")),
            Shortcut::new("Wheel", t!("key_wheel")),
        ],
    )]
}
