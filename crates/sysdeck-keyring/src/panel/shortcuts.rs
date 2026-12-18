//! The keys the panel lists in the help.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_title"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_copy")),
            Shortcut::new("a", t!("key_add")),
            Shortcut::new("e", t!("key_edit")),
            Shortcut::new("x", t!("key_delete")),
            Shortcut::new("L", t!("key_lock")),
            Shortcut::new("u", t!("key_unlock")),
            Shortcut::new("P", t!("key_password")),
            Shortcut::new("i", t!("key_import")),
            Shortcut::new("E", t!("key_export")),
            Shortcut::new("R", t!("key_reload")),
            Shortcut::new("l", t!("key_login")),
            Shortcut::new("r", t!("key_refresh")),
        ],
    )]
}
