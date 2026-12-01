//! Turns a key press into the bytes a terminal program expects (xterm style).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const ESC: u8 = 0x1b;
/// The tilde codes of F5 to F12.
const FUNCTION_CODES: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];

/// The bytes for `key`, or `None` for a key a terminal has no code for.
/// `application_cursor` is the program's request for `ESC O A` instead of `ESC [ A`.
pub fn encode(key: KeyEvent, application_cursor: bool) -> Option<Vec<u8>> {
    let mods = key.modifiers;
    let bytes = match key.code {
        KeyCode::Char(c) => return character(c, mods),
        KeyCode::Enter => vec![b'\r'],
        KeyCode::Tab => vec![b'\t'],
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Backspace => vec![0x7f],
        KeyCode::Esc => vec![ESC],
        KeyCode::Up => cursor(b'A', mods, application_cursor),
        KeyCode::Down => cursor(b'B', mods, application_cursor),
        KeyCode::Right => cursor(b'C', mods, application_cursor),
        KeyCode::Left => cursor(b'D', mods, application_cursor),
        KeyCode::Home => cursor(b'H', mods, application_cursor),
        KeyCode::End => cursor(b'F', mods, application_cursor),
        KeyCode::Insert => tilde(2, mods),
        KeyCode::Delete => tilde(3, mods),
        KeyCode::PageUp => tilde(5, mods),
        KeyCode::PageDown => tilde(6, mods),
        KeyCode::F(n) => function(n, mods)?,
        _ => return None,
    };
    Some(bytes)
}

/// `1 + shift + 2 alt + 4 ctrl`, the way xterm numbers modifiers.
fn modifier_code(mods: KeyModifiers) -> u8 {
    1 + u8::from(mods.contains(KeyModifiers::SHIFT))
        + 2 * u8::from(mods.contains(KeyModifiers::ALT))
        + 4 * u8::from(mods.contains(KeyModifiers::CONTROL))
}

fn cursor(letter: u8, mods: KeyModifiers, application: bool) -> Vec<u8> {
    match (modifier_code(mods), application) {
        (1, false) => vec![ESC, b'[', letter],
        (1, true) => vec![ESC, b'O', letter],
        (code, _) => format!("\x1b[1;{code}{}", letter as char).into_bytes(),
    }
}

fn tilde(number: u8, mods: KeyModifiers) -> Vec<u8> {
    match modifier_code(mods) {
        1 => format!("\x1b[{number}~").into_bytes(),
        code => format!("\x1b[{number};{code}~").into_bytes(),
    }
}

fn function(n: u8, mods: KeyModifiers) -> Option<Vec<u8>> {
    match n {
        1..=4 => {
            let letter = b"PQRS"[usize::from(n - 1)];
            Some(match modifier_code(mods) {
                1 => vec![ESC, b'O', letter],
                code => format!("\x1b[1;{code}{}", letter as char).into_bytes(),
            })
        }
        5..=12 => Some(tilde(FUNCTION_CODES[usize::from(n - 5)], mods)),
        _ => None,
    }
}

fn character(c: char, mods: KeyModifiers) -> Option<Vec<u8>> {
    let base = if mods.contains(KeyModifiers::CONTROL) {
        vec![control(c)?]
    } else {
        c.to_string().into_bytes()
    };
    if mods.contains(KeyModifiers::ALT) {
        return Some([&[ESC][..], &base].concat());
    }
    Some(base)
}

fn control(c: char) -> Option<u8> {
    match c {
        'a'..='z' | 'A'..='Z' => Some(c.to_ascii_lowercase() as u8 - b'a' + 1),
        '@' | ' ' => Some(0),
        '[' => Some(ESC),
        '\\' => Some(0x1c),
        ']' => Some(0x1d),
        '^' => Some(0x1e),
        '_' | '/' => Some(0x1f),
        '?' => Some(0x7f),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, mods: KeyModifiers) -> Option<Vec<u8>> {
        encode(KeyEvent::new(code, mods), false)
    }

    const NONE: KeyModifiers = KeyModifiers::NONE;

    #[test]
    fn text_goes_as_utf8() {
        assert_eq!(key(KeyCode::Char('a'), NONE).unwrap(), b"a");
        assert_eq!(key(KeyCode::Char('ñ'), NONE).unwrap(), "ñ".as_bytes());
    }

    #[test]
    fn control_letters_are_control_codes() {
        assert_eq!(key(KeyCode::Char('c'), KeyModifiers::CONTROL).unwrap(), [3]);
        assert_eq!(key(KeyCode::Char('D'), KeyModifiers::CONTROL).unwrap(), [4]);
        assert_eq!(
            key(KeyCode::Char('['), KeyModifiers::CONTROL).unwrap(),
            [ESC]
        );
        assert_eq!(key(KeyCode::Char('5'), KeyModifiers::CONTROL), None);
    }

    #[test]
    fn alt_prefixes_an_escape() {
        assert_eq!(
            key(KeyCode::Char('x'), KeyModifiers::ALT).unwrap(),
            b"\x1bx"
        );
    }

    #[test]
    fn editing_keys() {
        assert_eq!(key(KeyCode::Enter, NONE).unwrap(), b"\r");
        assert_eq!(key(KeyCode::Tab, NONE).unwrap(), b"\t");
        assert_eq!(key(KeyCode::Backspace, NONE).unwrap(), [0x7f]);
        assert_eq!(key(KeyCode::BackTab, NONE).unwrap(), b"\x1b[Z");
        assert_eq!(key(KeyCode::Delete, NONE).unwrap(), b"\x1b[3~");
        assert_eq!(key(KeyCode::PageDown, NONE).unwrap(), b"\x1b[6~");
    }

    #[test]
    fn arrows_follow_the_application_cursor_mode_and_carry_modifiers() {
        assert_eq!(
            encode(KeyEvent::new(KeyCode::Up, NONE), false).unwrap(),
            b"\x1b[A"
        );
        assert_eq!(
            encode(KeyEvent::new(KeyCode::Up, NONE), true).unwrap(),
            b"\x1bOA"
        );
        let ctrl = KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL);
        assert_eq!(encode(ctrl, true).unwrap(), b"\x1b[1;5C");
        let shift_alt = KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT | KeyModifiers::ALT);
        assert_eq!(encode(shift_alt, false).unwrap(), b"\x1b[1;4D");
    }

    #[test]
    fn escape_and_insert() {
        assert_eq!(key(KeyCode::Esc, NONE).unwrap(), [ESC]);
        assert_eq!(key(KeyCode::Insert, NONE).unwrap(), b"\x1b[2~");
    }

    #[test]
    fn every_cursor_key_has_its_own_letter_in_both_modes() {
        let keys = [
            (KeyCode::Up, b'A'),
            (KeyCode::Down, b'B'),
            (KeyCode::Right, b'C'),
            (KeyCode::Left, b'D'),
            (KeyCode::Home, b'H'),
            (KeyCode::End, b'F'),
        ];
        for (code, letter) in keys {
            let event = KeyEvent::new(code, NONE);
            assert_eq!(encode(event, false).unwrap(), [ESC, b'[', letter]);
            assert_eq!(encode(event, true).unwrap(), [ESC, b'O', letter]);
        }
    }

    #[test]
    fn control_punctuation_gives_the_codes_of_the_ascii_table() {
        let codes = [
            ('@', 0),
            (' ', 0),
            ('\\', 0x1c),
            (']', 0x1d),
            ('^', 0x1e),
            ('_', 0x1f),
            ('/', 0x1f),
            ('?', 0x7f),
        ];
        for (c, code) in codes {
            assert_eq!(
                key(KeyCode::Char(c), KeyModifiers::CONTROL).unwrap(),
                [code]
            );
        }
    }

    #[test]
    fn function_keys() {
        assert_eq!(key(KeyCode::F(1), NONE).unwrap(), b"\x1bOP");
        assert_eq!(key(KeyCode::F(5), NONE).unwrap(), b"\x1b[15~");
        assert_eq!(key(KeyCode::F(12), NONE).unwrap(), b"\x1b[24~");
        assert_eq!(
            key(KeyCode::F(2), KeyModifiers::SHIFT).unwrap(),
            b"\x1b[1;2Q"
        );
        assert_eq!(key(KeyCode::F(13), NONE), None);
    }

    #[test]
    fn keys_a_terminal_has_no_code_for_give_nothing() {
        assert_eq!(key(KeyCode::CapsLock, NONE), None);
    }
}
