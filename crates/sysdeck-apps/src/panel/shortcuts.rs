//! Help modal shortcut listing (`?`) for the Apps panel.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups(filter: &str) -> Vec<ShortcutGroup> {
    let mut list = vec![
        Shortcut::new("j/k PgUp/PgDn", t!("key_select")),
        Shortcut::new("Home/End", t!("key_ends")),
        Shortcut::new("Enter / o", t!("key_launch")),
        Shortcut::new("g", t!("key_gpu")),
        Shortcut::new("f", t!("key_pin")),
        Shortcut::new("n", t!("key_new")),
        Shortcut::new("e", t!("key_edit")),
        Shortcut::new("x", t!("key_delete")),
        Shortcut::new("t", t!("key_stop")),
        Shortcut::new("l", t!("key_log")),
        Shortcut::new("c", t!("key_clear")),
        Shortcut::new("/", t!("key_filter")),
    ];
    if !filter.is_empty() {
        list.push(Shortcut::new("c", t!("key_clear_filter")));
    }
    list.push(Shortcut::new("r", t!("key_refresh")));
    list.push(Shortcut::new("#", t!("key_nixos")));
    list.push(Shortcut::new("Wheel", t!("key_wheel")));
    vec![ShortcutGroup::new(t!("keys_apps"), list)]
}
