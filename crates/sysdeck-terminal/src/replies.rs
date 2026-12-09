//! What the terminal answers when the program asks about it. Programs such as atuin ask
//! where the cursor is (`CSI 6n`) and give up with an error if nobody answers.

/// Most bytes of answers kept between two takes. A program that asks without end gets no
/// more than this from one batch of output.
const MAX_PENDING: usize = 256;

/// The answers queued while the output was parsed.
#[derive(Default)]
pub struct Replies(Vec<u8>);

impl Replies {
    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.0)
    }

    fn push(&mut self, answer: &[u8]) {
        if self.0.len() + answer.len() <= MAX_PENDING {
            self.0.extend_from_slice(answer);
        }
    }
}

impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        intermediate: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if intermediate.is_some() || c != 'n' {
            return;
        }
        match params.first().and_then(|p| p.first()) {
            Some(5) => self.push(b"\x1b[0n"),
            Some(6) => {
                let (row, col) = screen.cursor_position();
                self.push(
                    format!("\x1b[{};{}R", row.saturating_add(1), col.saturating_add(1)).as_bytes(),
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use super::*;

    fn asked(input: &[u8]) -> Vec<u8> {
        let size = NonZeroU16::new(10).unwrap();
        let mut parser = vt100::Parser::new_with_callbacks(size, size, 0, Replies::default());
        parser.process(input);
        parser.callbacks_mut().take()
    }

    #[test]
    fn the_cursor_position_is_answered_from_one() {
        assert_eq!(asked(b"\x1b[6n"), b"\x1b[1;1R");
        assert_eq!(asked(b"ab\r\ncd\x1b[6n"), b"\x1b[2;3R");
    }

    #[test]
    fn the_status_report_says_ready() {
        assert_eq!(asked(b"\x1b[5n"), b"\x1b[0n");
    }

    #[test]
    fn other_questions_get_no_answer() {
        assert!(asked(b"\x1b[7n\x1b[?6n\x1b[1;2H").is_empty());
    }

    #[test]
    fn a_flood_of_questions_is_bounded() {
        let flood = b"\x1b[6n".repeat(10_000);
        assert!(asked(&flood).len() <= MAX_PENDING);
    }
}
