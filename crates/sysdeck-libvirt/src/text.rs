//! The one function every text that comes from libvirt goes through before it is drawn or logged.
//!
//! Controls (C0, DEL, C1, line and paragraph separators) become U+FFFD, so a domain named
//! `ESC ] 52 ; ...` is shown as text and never reaches the terminal as a sequence. Bidi and
//! zero-width format characters are removed. The result is cut by characters.

use std::fmt;

const REPLACEMENT: char = '\u{FFFD}';
const ELLIPSIS: char = '\u{2026}';

/// A text that went through [`sanitize`]: the type is the proof.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SafeText(String);

impl SafeText {
    /// Sanitizes `raw` and cuts it to `max_chars` characters.
    pub fn new(raw: &str, max_chars: usize) -> Self {
        Self(sanitize(raw, max_chars))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for SafeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Replaces controls, drops format characters and cuts to `max_chars`, ending in an ellipsis
/// when something was cut. Reads no more of `raw` than the cut needs.
pub fn sanitize(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (count, c) in raw.chars().filter_map(clean).enumerate() {
        if count == max_chars {
            out.pop();
            out.push(ELLIPSIS);
            return out;
        }
        out.push(c);
    }
    out
}

fn clean(c: char) -> Option<char> {
    if is_format(c) {
        None
    } else if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
        Some(REPLACEMENT)
    } else {
        Some(c)
    }
}

fn is_format(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}'
        | '\u{E0000}'..='\u{E007F}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_unchanged() {
        assert_eq!(sanitize("win11 dev", 64), "win11 dev");
    }

    #[test]
    fn escape_and_controls_become_the_replacement() {
        assert_eq!(
            sanitize("a\u{1b}]52;c;x\u{7}b", 64),
            "a\u{FFFD}]52;c;x\u{FFFD}b"
        );
        assert_eq!(
            sanitize("a\nb\u{85}c\u{2028}d\u{7f}", 64),
            "a\u{FFFD}b\u{FFFD}c\u{FFFD}d\u{FFFD}"
        );
    }

    #[test]
    fn bidi_and_zero_width_are_removed() {
        assert_eq!(
            sanitize("a\u{202E}b\u{200B}c\u{FEFF}d\u{2066}e\u{AD}f", 64),
            "abcdef"
        );
    }

    #[test]
    fn a_long_text_is_cut_with_an_ellipsis_at_exactly_the_limit() {
        assert_eq!(sanitize("abcd", 4), "abcd");
        assert_eq!(sanitize("abcde", 4), "abc\u{2026}");
        assert_eq!(sanitize("abcde", 1), "\u{2026}");
    }

    #[test]
    fn a_zero_limit_leaves_only_the_ellipsis_for_a_non_empty_text() {
        assert_eq!(sanitize("", 0), "");
        assert_eq!(sanitize("a", 0), "\u{2026}");
    }

    #[test]
    fn the_cut_counts_characters_not_bytes() {
        assert_eq!(sanitize("\u{e9}\u{e9}\u{e9}", 3), "\u{e9}\u{e9}\u{e9}");
    }

    #[test]
    fn safe_text_shows_what_was_sanitized() {
        let text = SafeText::new("x\u{1b}y", 8);
        assert_eq!(text.as_str(), "x\u{FFFD}y");
        assert_eq!(text.to_string(), "x\u{FFFD}y");
        assert!(!text.is_empty());
        assert!(SafeText::default().is_empty());
    }
}
