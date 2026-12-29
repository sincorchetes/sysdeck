//! A key of the keyboard, as what a terminal program expects to read: the same bytes that
//! `sysdeck-window` writes for the keys of winit, from what `sysdeck-wayland` tells of a key.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sysdeck_wayland::seat::keyboard::{Keysym, Modifiers};

fn modifiers(held: Modifiers) -> KeyModifiers {
    let mut found = KeyModifiers::NONE;
    for (on, modifier) in [
        (held.shift, KeyModifiers::SHIFT),
        (held.ctrl, KeyModifiers::CONTROL),
        (held.alt, KeyModifiers::ALT),
    ] {
        if on {
            found |= modifier;
        }
    }
    found
}

/// The keys that are not text. The keypad ones are the same keys.
fn named(keysym: Keysym) -> Option<KeyCode> {
    Some(match keysym {
        Keysym::Return | Keysym::KP_Enter => KeyCode::Enter,
        Keysym::Tab | Keysym::KP_Tab => KeyCode::Tab,
        // What the layout gives for Shift and Tab.
        Keysym::ISO_Left_Tab => KeyCode::BackTab,
        Keysym::BackSpace => KeyCode::Backspace,
        Keysym::Escape => KeyCode::Esc,
        Keysym::Up | Keysym::KP_Up => KeyCode::Up,
        Keysym::Down | Keysym::KP_Down => KeyCode::Down,
        Keysym::Left | Keysym::KP_Left => KeyCode::Left,
        Keysym::Right | Keysym::KP_Right => KeyCode::Right,
        Keysym::Home | Keysym::KP_Home => KeyCode::Home,
        Keysym::End | Keysym::KP_End => KeyCode::End,
        Keysym::Page_Up | Keysym::KP_Page_Up => KeyCode::PageUp,
        Keysym::Page_Down | Keysym::KP_Page_Down => KeyCode::PageDown,
        Keysym::Insert | Keysym::KP_Insert => KeyCode::Insert,
        Keysym::Delete | Keysym::KP_Delete => KeyCode::Delete,
        Keysym::F1 => KeyCode::F(1),
        Keysym::F2 => KeyCode::F(2),
        Keysym::F3 => KeyCode::F(3),
        Keysym::F4 => KeyCode::F(4),
        Keysym::F5 => KeyCode::F(5),
        Keysym::F6 => KeyCode::F(6),
        Keysym::F7 => KeyCode::F(7),
        Keysym::F8 => KeyCode::F(8),
        Keysym::F9 => KeyCode::F(9),
        Keysym::F10 => KeyCode::F(10),
        Keysym::F11 => KeyCode::F(11),
        Keysym::F12 => KeyCode::F(12),
        _ => return None,
    })
}

/// The bytes that a press writes to the program, or `None` when it writes nothing (a modifier alone,
/// a key a terminal has no code for, or one held with the logo key, which belongs to the compositor).
///
/// `utf8` is what the layout makes of the press. With Ctrl or Alt it is not used: the layout makes
/// control characters or nothing, and the key itself is what the program wants.
/// `application_cursor` is the program's request for `ESC O A` and not `ESC [ A`.
pub fn bytes(
    keysym: Keysym,
    utf8: Option<&str>,
    held: Modifiers,
    application_cursor: bool,
) -> Option<Vec<u8>> {
    if held.logo {
        return None;
    }
    let mut shown = modifiers(held);
    let code = match named(keysym) {
        Some(code) => code,
        None if held.ctrl || held.alt => KeyCode::Char(keysym.key_char()?),
        None => {
            return utf8
                .filter(|text| !text.is_empty())
                .map(|text| text.as_bytes().to_vec());
        }
    };
    if code == KeyCode::BackTab {
        // `BackTab` already says Shift: with it, the code would be that of a Shift with Shift.
        shown.remove(KeyModifiers::SHIFT);
    }
    sysdeck_terminal::host::encode_key(KeyEvent::new(code, shown), application_cursor)
}

#[cfg(test)]
mod tests;
