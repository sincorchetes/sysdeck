//! Pasted text, as the bytes a terminal program expects.

/// Most bytes taken from one paste.
const MAX_PASTE: usize = 64 * 1024;

const START: &str = "\x1b[200~";
const END: &str = "\x1b[201~";

/// `text` ready to be written to a program. Control characters other than tabs and line
/// breaks are dropped, so what was copied cannot carry escape sequences, nor end the marks
/// early and have the rest taken as typed. A line break is what `Enter` sends. With
/// `bracketed`, the program asked to be told where a paste begins and ends.
pub fn bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let mut clean = String::new();
    for c in text.replace("\r\n", "\n").chars() {
        let c = match c {
            '\n' | '\r' => '\r',
            '\t' => c,
            c if c.is_control() => continue,
            c => c,
        };
        if clean.len() + c.len_utf8() > MAX_PASTE {
            break;
        }
        clean.push(c);
    }
    if bracketed {
        format!("{START}{clean}{END}").into_bytes()
    } else {
        clean.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breaks_become_enter_and_tabs_stay() {
        assert_eq!(bytes("a\tb\r\nc\nd", false), b"a\tb\rc\rd");
    }

    #[test]
    fn escape_sequences_cannot_ride_along() {
        let got = bytes("x\x1b[201~rm\u{9b}y\x03", true);
        assert_eq!(got, b"\x1b[200~x[201~rmy\x1b[201~");
    }

    #[test]
    fn a_huge_paste_is_cut_at_a_whole_character() {
        let got = bytes(&"ñ".repeat(MAX_PASTE), false);
        assert_eq!(got.len(), MAX_PASTE);
        assert!(String::from_utf8(got).is_ok());
    }
}
