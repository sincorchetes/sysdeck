//! The keys of the panel, as the help lists them.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_mobile"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_connect")),
            Shortcut::new("d", t!("key_disconnect")),
            Shortcut::new("u", t!("key_unlock")),
            Shortcut::new("n", t!("key_new")),
            Shortcut::new("e", t!("key_edit")),
            Shortcut::new("x", t!("key_delete")),
        ],
    )]
}
