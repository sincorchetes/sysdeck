//! The keys of the panel, as the help lists them.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_wifi"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_connect")),
            Shortcut::new("a", t!("key_hidden")),
            Shortcut::new("H", t!("key_hotspot")),
            Shortcut::new("K", t!("key_keyring")),
            Shortcut::new("r", t!("key_internet")),
            Shortcut::new("e", t!("key_edit")),
            Shortcut::new("o", t!("key_settings")),
            Shortcut::new("x", t!("key_forget")),
            Shortcut::new("s", t!("key_scan")),
            Shortcut::new("d", t!("key_disconnect")),
            Shortcut::new("p", t!("key_power")),
        ],
    )]
}
