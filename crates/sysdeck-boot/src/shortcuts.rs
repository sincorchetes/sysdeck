//! The keys listed in the help (`?`), by tab.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

use crate::tabs::Tab;

const COMMON: [(&str, &str); 3] = [
    ("Tab / Shift+Tab", "keys.tabs"),
    ("j/k", "keys.select"),
    ("r", "keys.reload"),
];
const LOADER: [(&str, &str); 7] = [
    ("Enter", "keys.entry"),
    ("f", "keys.setup"),
    ("c", "keys.cancel"),
    ("d", "keys.default"),
    ("u", "keys.unset"),
    ("t", "keys.timeout"),
    ("e", "keys.edit"),
];
const FIRMWARE: [(&str, &str); 7] = [
    ("Enter", "keys.efi_next"),
    ("c", "keys.efi_clear"),
    ("J/K", "keys.efi_move"),
    ("w", "keys.efi_write"),
    ("a", "keys.efi_active"),
    ("x", "keys.efi_delete"),
    ("t", "keys.timeout"),
];
const KERNEL: [(&str, &str); 3] = [("a", "keys.add"), ("x", "keys.remove"), ("e", "keys.edit")];
const SECURE: [(&str, &str); 6] = [
    ("s", "keys.status"),
    ("v", "keys.verify"),
    ("n", "keys.create"),
    ("E", "keys.enroll"),
    ("g", "keys.sign"),
    ("m", "keys.owner_key"),
];

fn group(title: &str, keys: &[(&str, &str)]) -> ShortcutGroup {
    let list = keys
        .iter()
        .map(|(key, words)| Shortcut::new(*key, t!(*words)))
        .collect();
    ShortcutGroup::new(t!(title), list)
}

pub fn groups() -> Vec<ShortcutGroup> {
    vec![
        group("title", &COMMON),
        group(Tab::Loader.key(), &LOADER),
        group(Tab::Firmware.key(), &FIRMWARE),
        group(Tab::Kernel.key(), &KERNEL),
        group(Tab::Secure.key(), &SECURE),
    ]
}
