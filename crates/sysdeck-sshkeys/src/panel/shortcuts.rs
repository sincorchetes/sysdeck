//! The keys the panel lists in the help.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_title"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_copy")),
            Shortcut::new("g", t!("key_generate")),
            Shortcut::new("e", t!("key_comment")),
            Shortcut::new("p", t!("key_passphrase")),
            Shortcut::new("a", t!("key_add")),
            Shortcut::new("u", t!("key_remove")),
            Shortcut::new("x", t!("key_delete")),
            Shortcut::new("r", t!("key_refresh")),
        ],
    )]
}
