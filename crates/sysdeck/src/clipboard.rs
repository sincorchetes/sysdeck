//! Putting text on the clipboard of the host terminal.
//!
//! The way is an OSC 52 sequence that sysdeck writes itself, when the user asked a panel
//! to copy something. It is the only escape sequence of this kind that leaves sysdeck:
//! what a program inside a terminal panel asks for is understood and dropped.

use base64::{Engine, engine::general_purpose::STANDARD};

/// The sequence that sets the system clipboard of the host terminal to `text`. The text
/// travels base64-encoded, so nothing in it can end the sequence early or be taken for
/// another one.
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", STANDARD.encode(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_is_sent_as_base64_in_an_osc_52_sequence() {
        assert_eq!(osc52("hi"), "\x1b]52;c;aGk=\x07");
    }

    #[test]
    fn nothing_in_the_text_can_end_the_sequence_early() {
        let sequence = osc52("a\x07b\x1b\\c\u{e9}");
        let payload = sequence
            .strip_prefix("\x1b]52;c;")
            .and_then(|rest| rest.strip_suffix('\x07'))
            .unwrap();
        assert!(!payload.contains(['\x07', '\x1b']));
        assert_eq!(
            STANDARD.decode(payload).unwrap(),
            "a\x07b\x1b\\c\u{e9}".as_bytes()
        );
    }

    #[test]
    fn empty_text_is_an_empty_clipboard() {
        assert_eq!(osc52(""), "\x1b]52;c;\x07");
    }
}
