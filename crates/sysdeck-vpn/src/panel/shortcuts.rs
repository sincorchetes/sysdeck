//! The keys the panel lists in the help.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_vpn"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_toggle")),
            Shortcut::new("a", t!("key_add")),
            Shortcut::new("i", t!("key_import")),
            Shortcut::new("K", t!("key_keyring")),
            Shortcut::new("e", t!("key_edit")),
            Shortcut::new("o", t!("key_options")),
            Shortcut::new("O", t!("key_options_plain")),
            Shortcut::new("x", t!("key_delete")),
        ],
    )]
}
