//! The keys of the panel, as the help lists them.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub(super) fn groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_audio"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("key_select")),
            Shortcut::new("+/- = ] [", t!("key_volume")),
            Shortcut::new("1-9 0", t!("key_level")),
            Shortcut::new("m", t!("key_mute")),
            Shortcut::new("Enter/d", t!("key_default")),
            Shortcut::new("p", t!("key_profile")),
            Shortcut::new("Wheel", t!("key_wheel")),
        ],
    )]
}
