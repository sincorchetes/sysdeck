//! Help modal shortcut listing (`?`) for the Containers panel.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_containers"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("key_select")),
            Shortcut::new("Home/End", t!("key_ends")),
            Shortcut::new("s", t!("key_start")),
            Shortcut::new("t", t!("key_stop")),
            Shortcut::new("R", t!("key_restart")),
            Shortcut::new("p", t!("key_pause")),
            Shortcut::new("l / Enter", t!("key_logs")),
            Shortcut::new("o", t!("key_shell")),
            Shortcut::new("x", t!("key_remove")),
            Shortcut::new("E", t!("key_engine")),
            Shortcut::new("r", t!("key_refresh")),
            Shortcut::new("#", t!("key_nixos")),
            Shortcut::new("Wheel", t!("key_wheel")),
        ],
    )]
}
