//! The system clipboard. sysdeck asks to copy with the sequence terminals take (OSC 52), only
//! when the user selects something, and drops that sequence from the programs it runs.

use base64::{Engine, engine::general_purpose::STANDARD};
use sysdeck_terminal::{Colors, Replies};

/// Most of the encoded text taken from one request.
const MAX_ENCODED: usize = 1024 * 1024;

/// What the program asked of the window, until the window takes it: text to copy and the
/// answers to its questions about the terminal.
pub struct Requested {
    copy: Option<String>,
    replies: Replies,
}

impl Requested {
    /// `colors` are those the window paints with, for the programs that ask for them.
    pub fn new(colors: Colors) -> Self {
        Self {
            copy: None,
            replies: Replies::with_colors(colors),
        }
    }

    pub fn take_copy(&mut self) -> Option<String> {
        self.copy.take()
    }

    pub fn take_replies(&mut self) -> Vec<u8> {
        self.replies.take()
    }
}

impl vt100::Callbacks for Requested {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        intermediate: Option<u8>,
        second: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        self.replies
            .unhandled_csi(screen, intermediate, second, params, c);
    }

    fn unhandled_osc(&mut self, screen: &mut vt100::Screen, params: &[&[u8]]) {
        self.replies.unhandled_osc(screen, params);
    }

    fn copy_to_clipboard(&mut self, _: &mut vt100::Screen, _: &[u8], data: &[u8]) {
        if data.len() <= MAX_ENCODED
            && let Ok(bytes) = STANDARD.decode(data)
            && let Ok(text) = String::from_utf8(bytes)
        {
            self.copy = Some(text);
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

    /// The clipboard of the session if the window `has` one, and otherwise none, which is not
    /// even looked for: nothing is copied and nothing is pasted.
    pub fn of(has: bool) -> Self {
        if has { Self::new() } else { Self(None) }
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

    fn parsed(output: &[u8]) -> vt100::Parser<Requested> {
        let size = NonZeroU16::new(10).unwrap();
        let colors = Colors {
            foreground: [0xcd, 0xd6, 0xf4],
            background: [0x1e, 0x1e, 0x2e],
        };
        let mut parser = vt100::Parser::new_with_callbacks(size, size, 0, Requested::new(colors));
        parser.process(output);
        parser
    }

    fn asked(output: &[u8]) -> Option<String> {
        parsed(output).callbacks_mut().take_copy()
    }

    #[test]
    fn a_window_with_no_clipboard_copies_and_pastes_nothing() {
        let mut none = Clipboard::of(false);
        none.copy("secret".to_owned());
        assert_eq!(none.text(), None);
    }

    #[test]
    fn the_questions_about_the_terminal_are_answered() {
        let mut parser = parsed(b"ab\x1b[6n\x1b]11;?\x07");
        assert_eq!(
            parser.callbacks_mut().take_replies(),
            b"\x1b[1;3R\x1b]11;rgb:1e1e/1e1e/2e2e\x1b\\"
        );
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
