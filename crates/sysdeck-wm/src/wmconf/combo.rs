//! A key with the modifiers held: `mod+shift+Return`, `ctrl+shift+p`, `XF86AudioMute`.
//!
//! `mod` is the main modifier of the shortcuts (Alt nested, Super on the bare screen);
//! `ctrl`, `shift`, `alt` and `super` are those physical keys.

use sysdeck_compositor::input::keyboard::{Keysym, ModifiersState, xkb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Combo {
    main: bool,
    ctrl: bool,
    shift: bool,
    alt: bool,
    logo: bool,
    key: u32,
}

impl Combo {
    /// What a combo written in the file says. The key is a name of xkb, with no regard to case.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut parts: Vec<&str> = text.split('+').collect();
        let name = parts.pop().filter(|name| !name.is_empty());
        let name = name.ok_or("a combo ends with a key")?;
        let key = xkb::keysym_from_name(name, xkb::KEYSYM_CASE_INSENSITIVE);
        if key.raw() == 0 {
            return Err(format!("{name} is not the name of a key"));
        }
        let mut combo = Self {
            main: false,
            ctrl: false,
            shift: false,
            alt: false,
            logo: false,
            key: key.raw(),
        };
        for modifier in parts {
            match modifier.to_ascii_lowercase().as_str() {
                "mod" => combo.main = true,
                "ctrl" | "control" => combo.ctrl = true,
                "shift" => combo.shift = true,
                "alt" => combo.alt = true,
                "super" | "logo" | "win" => combo.logo = true,
                other => return Err(format!("{other} is not a modifier")),
            }
        }
        Ok(combo)
    }

    /// What is held, read the two ways a combo can say it: with the main modifier named
    /// `mod` (and then it is not also `alt` or `super`), or with the keys as they are.
    pub fn held(modifiers: &ModifiersState, bare: bool, key: Keysym) -> [Self; 2] {
        let physical = Self {
            main: false,
            ctrl: modifiers.ctrl,
            shift: modifiers.shift,
            alt: modifiers.alt,
            logo: modifiers.logo,
            key: key.raw(),
        };
        let main = if bare { modifiers.logo } else { modifiers.alt };
        let named = Self {
            main,
            alt: physical.alt && bare,
            logo: physical.logo && !bare,
            ..physical
        };
        [named, physical]
    }
}
