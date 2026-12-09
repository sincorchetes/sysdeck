//! What the terminal answers when the program asks about it. Programs such as atuin ask
//! where the cursor is (`CSI 6n`) and give up with an error if nobody answers; others (vim,
//! fish, tmux, yazi...) ask who the terminal is, its colors or its size and wait for a timeout.
//!
//! Only what the terminal really knows is answered. A question about something it does not
//! support (the kitty keyboard protocol, graphics) gets no answer on purpose: programs send
//! the device attributes query right after such a question, and its answer, arriving first,
//! is how they learn the feature is missing.

/// Most bytes of answers kept between two takes. A program that asks without end gets no
/// more than this from one batch of output.
const MAX_PENDING: usize = 256;

type Rgb = [u8; 3];

/// The colors the program sees by default, for the programs that ask (`OSC 10` and `OSC 11`).
/// A terminal that paints with the colors of the one underneath does not know them.
#[derive(Clone, Copy)]
pub struct Colors {
    pub foreground: Rgb,
    pub background: Rgb,
}

/// The answers queued while the output was parsed.
#[derive(Default)]
pub struct Replies {
    pending: Vec<u8>,
    colors: Option<Colors>,
}

impl Replies {
    pub fn with_colors(colors: Colors) -> Self {
        Self {
            pending: Vec::new(),
            colors: Some(colors),
        }
    }

    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending)
    }

    fn push(&mut self, answer: &str) {
        if self.pending.len() + answer.len() <= MAX_PENDING {
            self.pending.extend_from_slice(answer.as_bytes());
        }
    }

    fn color(&mut self, code: &[u8], colors: Colors) {
        let (number, [r, g, b]) = match code {
            b"10" => (10, colors.foreground),
            _ => (11, colors.background),
        };
        self.push(&format!(
            "\x1b]{number};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x1b\\"
        ));
    }
}

impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        first: Option<u8>,
        second: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let param = params.first().and_then(|p| p.first()).copied();
        let (rows, cols) = screen.size();
        let (row, col) = screen.cursor_position();
        match (first, second, c, param) {
            (None, _, 'n', Some(5)) => self.push("\x1b[0n"),
            (None, _, 'n', Some(6)) => self.push(&format!("\x1b[{};{}R", row + 1, col + 1)),
            (Some(b'?'), _, 'n', Some(6)) => self.push(&format!("\x1b[?{};{}R", row + 1, col + 1)),
            (None, _, 'c', None | Some(0)) => self.push("\x1b[?62;22c"),
            (Some(b'>'), _, 'c', None | Some(0)) => self.push("\x1b[>0;0;0c"),
            (Some(b'>'), _, 'q', None | Some(0)) => {
                self.push(concat!(
                    "\x1bP>|sysdeck ",
                    env!("CARGO_PKG_VERSION"),
                    "\x1b\\"
                ));
            }
            (None, _, 't', Some(18)) => {
                self.push(&format!("\x1b[8;{};{}t", rows.get(), cols.get()))
            }
            (Some(b'$'), _, 'p', Some(mode)) => self.push(&format!("\x1b[{mode};0$y")),
            (Some(b'?'), Some(b'$'), 'p', Some(mode)) => self.push(&format!("\x1b[?{mode};0$y")),
            _ => {}
        }
    }

    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        if let [code @ (b"10" | b"11"), b"?"] = params
            && let Some(colors) = self.colors
        {
            self.color(code, colors);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use super::*;

    const COLORS: Colors = Colors {
        foreground: [0xcd, 0xd6, 0xf4],
        background: [0x1e, 0x1e, 0x2e],
    };

    fn asked_by(replies: Replies, input: &[u8]) -> String {
        let (rows, cols) = (NonZeroU16::new(24).unwrap(), NonZeroU16::new(80).unwrap());
        let mut parser = vt100::Parser::new_with_callbacks(rows, cols, 0, replies);
        parser.process(input);
        String::from_utf8(parser.callbacks_mut().take()).unwrap()
    }

    fn asked(input: &[u8]) -> String {
        asked_by(Replies::default(), input)
    }

    #[test]
    fn the_cursor_position_is_answered_from_one() {
        assert_eq!(asked(b"\x1b[6n"), "\x1b[1;1R");
        assert_eq!(asked(b"ab\r\ncd\x1b[6n"), "\x1b[2;3R");
        assert_eq!(asked(b"ab\x1b[?6n"), "\x1b[?1;3R");
    }

    #[test]
    fn the_status_report_says_ready() {
        assert_eq!(asked(b"\x1b[5n"), "\x1b[0n");
    }

    #[test]
    fn the_device_attributes_are_answered() {
        assert_eq!(asked(b"\x1b[c"), "\x1b[?62;22c");
        assert_eq!(asked(b"\x1b[0c"), "\x1b[?62;22c");
        assert_eq!(asked(b"\x1b[>c"), "\x1b[>0;0;0c");
        assert_eq!(asked(b"\x1b[1c"), "");
    }

    #[test]
    fn the_name_and_version_are_answered() {
        let answer = asked(b"\x1b[>q");
        assert!(answer.starts_with("\x1bP>|sysdeck "));
        assert!(answer.ends_with("\x1b\\"));
    }

    #[test]
    fn the_size_in_cells_is_answered() {
        assert_eq!(asked(b"\x1b[18t"), "\x1b[8;24;80t");
        assert_eq!(asked(b"\x1b[14t"), "");
    }

    #[test]
    fn a_mode_asked_about_is_reported_as_not_recognized() {
        assert_eq!(asked(b"\x1b[?2026$p"), "\x1b[?2026;0$y");
        assert_eq!(asked(b"\x1b[4$p"), "\x1b[4;0$y");
    }

    #[test]
    fn the_colors_are_answered_only_when_known() {
        let known = Replies::with_colors(COLORS);
        assert_eq!(
            asked_by(known, b"\x1b]11;?\x07"),
            "\x1b]11;rgb:1e1e/1e1e/2e2e\x1b\\"
        );
        let known = Replies::with_colors(COLORS);
        assert_eq!(
            asked_by(known, b"\x1b]10;?\x1b\\"),
            "\x1b]10;rgb:cdcd/d6d6/f4f4\x1b\\"
        );
        assert_eq!(asked(b"\x1b]11;?\x07"), "");
    }

    #[test]
    fn what_the_terminal_does_not_support_gets_no_answer() {
        assert_eq!(asked(b"\x1b[?u\x1b[7n\x1b[?1;2H\x1b[16t"), "");
        assert_eq!(asked(b"\x1b]11;rgb:00/00/00\x07"), "");
    }

    #[test]
    fn a_flood_of_questions_is_bounded() {
        let flood = b"\x1b[6n\x1b[c\x1b[>q".repeat(10_000);
        assert!(asked(&flood).len() <= MAX_PENDING);
    }
}
