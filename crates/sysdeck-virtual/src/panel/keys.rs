//! The keys of the panel, as the help lists them.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_virtual"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_connect")),
            Shortcut::new("n", t!("key_bridge")),
            Shortcut::new("v", t!("key_vlan")),
            Shortcut::new("p", t!("key_pppoe")),
            Shortcut::new("t", t!("key_tunnel")),
            Shortcut::new("e", t!("key_edit")),
            Shortcut::new("x", t!("key_delete")),
            Shortcut::new("d", t!("key_disconnect")),
        ],
    )]
}
