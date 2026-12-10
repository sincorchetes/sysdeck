//! Keys of the window, as what a terminal program expects to read.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use winit::keyboard::{Key, ModifiersState, NamedKey};

fn modifiers(state: ModifiersState) -> KeyModifiers {
    let mut found = KeyModifiers::NONE;
    for (on, modifier) in [
        (state.shift_key(), KeyModifiers::SHIFT),
        (state.control_key(), KeyModifiers::CONTROL),
        (state.alt_key(), KeyModifiers::ALT),
    ] {
        if on {
            found |= modifier;
        }
    }
    found
}

fn named(key: NamedKey, shift: bool) -> Option<KeyCode> {
    Some(match key {
        NamedKey::Enter => KeyCode::Enter,
        NamedKey::Tab if shift => KeyCode::BackTab,
        NamedKey::Tab => KeyCode::Tab,
        NamedKey::Backspace => KeyCode::Backspace,
        NamedKey::Escape => KeyCode::Esc,
        NamedKey::Space => KeyCode::Char(' '),
        NamedKey::ArrowUp => KeyCode::Up,
        NamedKey::ArrowDown => KeyCode::Down,
        NamedKey::ArrowLeft => KeyCode::Left,
        NamedKey::ArrowRight => KeyCode::Right,
        NamedKey::Home => KeyCode::Home,
        NamedKey::End => KeyCode::End,
        NamedKey::PageUp => KeyCode::PageUp,
        NamedKey::PageDown => KeyCode::PageDown,
        NamedKey::Insert => KeyCode::Insert,
        NamedKey::Delete => KeyCode::Delete,
        NamedKey::F1 => KeyCode::F(1),
        NamedKey::F2 => KeyCode::F(2),
        NamedKey::F3 => KeyCode::F(3),
        NamedKey::F4 => KeyCode::F(4),
        NamedKey::F5 => KeyCode::F(5),
        NamedKey::F6 => KeyCode::F(6),
        NamedKey::F7 => KeyCode::F(7),
        NamedKey::F8 => KeyCode::F(8),
        NamedKey::F9 => KeyCode::F(9),
        NamedKey::F10 => KeyCode::F(10),
        NamedKey::F11 => KeyCode::F(11),
        NamedKey::F12 => KeyCode::F(12),
        _ => return None,
    })
}

/// The bytes a key press sends. `text` is what the keyboard layout composed.
pub fn key(
    logical: &Key,
    text: Option<&str>,
    state: ModifiersState,
    application_cursor: bool,
) -> Option<Vec<u8>> {
    let code = match logical {
        Key::Named(found) => named(*found, state.shift_key())?,
        // With Control or Alt the layout composes control characters or nothing: use the key.
        Key::Character(found) if state.control_key() || state.alt_key() => {
            KeyCode::Char(found.chars().next()?)
        }
        _ => {
            return text
                .filter(|t| !t.is_empty())
                .map(|t| t.as_bytes().to_vec());
        }
    };
    let event = KeyEvent::new(code, modifiers(state));
    sysdeck_terminal::host::encode_key(event, application_cursor)
}

#[cfg(test)]
mod tests {
    use winit::keyboard::SmolStr;

    use super::*;

    fn character(c: &str) -> Key {
        Key::Character(SmolStr::new(c))
    }

    #[test]
    fn typed_text_goes_as_the_layout_composed_it() {
        let none = ModifiersState::empty();
        let got = key(&character("e"), Some("é"), none, false);
        assert_eq!(got, Some("é".as_bytes().to_vec()));
        assert_eq!(key(&character("a"), None, none, false), None);
    }

    #[test]
    fn named_keys_and_control_go_as_a_terminal_writes_them() {
        let none = ModifiersState::empty();
        let named = |k| key(&Key::Named(k), None, none, false);
        assert_eq!(named(NamedKey::ArrowUp), Some(b"\x1b[A".to_vec()));
        assert_eq!(named(NamedKey::Enter), Some(b"\r".to_vec()));
        assert_eq!(named(NamedKey::Space), Some(b" ".to_vec()));
        let shift = ModifiersState::SHIFT;
        let back = key(&Key::Named(NamedKey::Tab), None, shift, false);
        assert_eq!(back, Some(b"\x1b[Z".to_vec()));
        let control = ModifiersState::CONTROL;
        let c = key(&character("c"), Some("\u{3}"), control, false);
        assert_eq!(c, Some(vec![3]));
    }
}
