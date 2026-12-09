//! The system clipboard. sysdeck asks to copy with the sequence terminals take (OSC 52), only
//! when the user selects something, and drops that sequence from the programs it runs.

use base64::{Engine, engine::general_purpose::STANDARD};

/// Most of the encoded text taken from one request.
const MAX_ENCODED: usize = 1024 * 1024;

/// What the program asked to copy, until the window takes it.
#[derive(Default)]
pub struct Requested(pub Option<String>);

impl vt100::Callbacks for Requested {
    fn copy_to_clipboard(&mut self, _: &mut vt100::Screen, _: &[u8], data: &[u8]) {
        if data.len() <= MAX_ENCODED
            && let Ok(bytes) = STANDARD.decode(data)
            && let Ok(text) = String::from_utf8(bytes)
        {
            self.0 = Some(text);
        }
    }
}

/// Kept for as long as the window lives: on Linux the owner of a copy is who serves it.
pub struct Clipboard(Option<arboard::Clipboard>);

impl Clipboard {
    pub fn new() -> Self {
        let found = arboard::Clipboard::new();
        if let Err(reason) = &found {
            eprintln!("sysdeck-window: there is no clipboard: {reason}");
        }
        Self(found.ok())
    }

    pub fn copy(&mut self, text: String) {
        if let Some(clipboard) = &mut self.0
            && let Err(reason) = clipboard.set_text(text)
        {
            eprintln!("sysdeck-window: could not copy: {reason}");
        }
    }

    pub fn text(&mut self) -> Option<String> {
        self.0.as_mut()?.get_text().ok()
    }
}

impl Default for Clipboard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use super::*;

    fn asked(output: &[u8]) -> Option<String> {
        let size = NonZeroU16::new(10).unwrap();
        let mut parser = vt100::Parser::new_with_callbacks(size, size, 0, Requested::default());
        parser.process(output);
        parser.callbacks_mut().0.take()
    }

    #[test]
    fn a_request_to_copy_is_decoded() {
        assert_eq!(asked(b"\x1b]52;c;aG9sYQ==\x07").as_deref(), Some("hola"));
    }

    #[test]
    fn what_is_not_text_is_ignored() {
        assert_eq!(asked(b"\x1b]52;c;***\x07"), None);
        assert_eq!(asked(b"\x1b]52;c;//8=\x07"), None);
        assert_eq!(asked(b"plain"), None);
    }
}
