//! The keys of the panel, as the help lists them.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_ethernet"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_connect")),
            Shortcut::new("e", t!("key_edit")),
            Shortcut::new("o", t!("key_settings")),
            Shortcut::new("L", t!("key_login")),
            Shortcut::new("b", t!("key_bond")),
            Shortcut::new("x", t!("key_delete_bond")),
            Shortcut::new("d", t!("key_disconnect")),
        ],
    )]
}
