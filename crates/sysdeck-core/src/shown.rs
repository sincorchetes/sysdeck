//! The characters that change how a line of text is drawn and are not seen: the marks that turn
//! the order of what follows (bidirectional), and the ones of no width. A text that is not ours
//! (what was copied, the name of a device) is shown without them, so that what it seems to say is
//! what it says (finding A-53 of the audit of 2026-12-29).

/// Whether `c` changes how the line is drawn without being seen.
pub fn is_hidden(c: char) -> bool {
    matches!(
        c,
        // Embeddings, overrides and isolates of the bidirectional algorithm.
        '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            // The marks of direction: left-to-right, right-to-left, Arabic.
            | '\u{200e}' | '\u{200f}' | '\u{061c}'
            // Of no width: space, non-joiner, joiner, word joiner, byte order mark.
            | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_of_direction_and_of_no_width_are_hidden_and_text_is_not() {
        for c in [
            '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}', '\u{200e}', '\u{200f}', '\u{061c}',
            '\u{200b}', '\u{200d}', '\u{2060}', '\u{feff}',
        ] {
            assert!(is_hidden(c), "{:04x}", u32::from(c));
        }
        for c in [
            'a', ' ', 'é', 'ש', '\u{2029}', '\u{2065}', '\u{202f}', '\u{200a}',
        ] {
            assert!(!is_hidden(c), "{:04x}", u32::from(c));
        }
    }
}
