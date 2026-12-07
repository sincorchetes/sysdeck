//! Help shortcut groups for the USB & Thunderbolt panel.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_usb"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("key_select")),
            Shortcut::new("Home/End", t!("key_ends")),
            Shortcut::new("a / Enter", t!("key_allow")),
            Shortcut::new("b", t!("key_block")),
            Shortcut::new("R", t!("key_reject")),
            Shortcut::new("P", t!("key_policy")),
            Shortcut::new("e", t!("key_enroll")),
            Shortcut::new("x", t!("key_forget")),
            Shortcut::new("g", t!("key_guard_unlock")),
            Shortcut::new("#", t!("key_nixos")),
            Shortcut::new("Wheel", t!("key_wheel")),
        ],
    )]
}
