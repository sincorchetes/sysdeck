// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A whole keymap, as a compositor gives it, with the few keys that the tests press.

/// `a` and `A` on the key that evdev calls 30 (`<AC01>`, 38 for xkb), `Escape`, a space, and the keys of
/// the modifiers.
pub const KEYMAP: &str = r#"xkb_keymap {
xkb_keycodes "test" {
    minimum = 8;
    maximum = 255;
    <ESC> = 9;
    <AC01> = 38;
    <SPCE> = 65;
    <LCTL> = 37;
    <LFSH> = 50;
};
xkb_types "test" {
    virtual_modifiers NumLock;
    type "ONE_LEVEL" {
        modifiers = none;
        map[none] = Level1;
    };
    type "TWO_LEVEL" {
        modifiers = Shift;
        map[Shift] = Level2;
    };
};
xkb_compat "test" {
};
xkb_symbols "test" {
    key <ESC> { type = "ONE_LEVEL", symbols[Group1] = [ Escape ] };
    key <AC01> { type = "TWO_LEVEL", symbols[Group1] = [ a, A ] };
    key <SPCE> { type = "ONE_LEVEL", symbols[Group1] = [ space ] };
    key <LCTL> { type = "ONE_LEVEL", repeat = false, symbols[Group1] = [ Control_L ] };
    key <LFSH> { type = "ONE_LEVEL", repeat = false, symbols[Group1] = [ Shift_L ] };
    modifier_map Control { <LCTL> };
    modifier_map Shift { <LFSH> };
};
};
"#;

/// The same, as the bytes of the file with the zero that ends them.
pub fn file() -> Vec<u8> {
    let mut bytes = KEYMAP.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// The key of the tests: the code of evdev.
pub const KEY_A: u32 = 30;
pub const KEY_ESC: u32 = 1;
pub const KEY_LEFTSHIFT: u32 = 42;
