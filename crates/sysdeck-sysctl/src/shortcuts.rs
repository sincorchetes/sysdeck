//! The keys listed in the help (`?`).

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

pub fn groups() -> Vec<ShortcutGroup> {
    let keys = [
        ("j/k", "keys.select"),
        ("Enter / Esc", "keys.open"),
        ("a", "keys.apply"),
        ("n", "keys.new"),
        ("i", "keys.import"),
        ("s", "keys.set"),
        ("x", "keys.remove"),
        ("c", "keys.clear"),
        ("r", "keys.reload"),
        ("#", "keys.nixos"),
    ];
    let list = keys
        .iter()
        .map(|(key, words)| Shortcut::new(*key, t!(*words)))
        .collect();
    vec![ShortcutGroup::new(t!("title"), list)]
}
