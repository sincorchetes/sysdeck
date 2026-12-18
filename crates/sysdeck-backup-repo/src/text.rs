//! Text that comes from a repository is untrusted: it is cleaned before anyone shows it.

use crate::limits::MAX_TEXT_CHARS;

/// `text` with every control character (and the Unicode line and paragraph separators and the
/// bidirectional overrides) replaced by `?`, cut to [`MAX_TEXT_CHARS`] characters.
pub fn sanitize(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT_CHARS)
        .map(|c| if is_unsafe(c) { '?' } else { c })
        .collect()
}

fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Whether a name may be addressed: no control character at all (a name with a newline is a
/// valid file name but a hostile one, and is left out of the listings).
pub(crate) fn is_plain(text: &str) -> bool {
    !text.chars().any(is_unsafe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_and_overrides_become_question_marks() {
        assert_eq!(
            sanitize("a\nb\0c\u{202E}d\u{2028}e\x1b[31m"),
            "a?b?c?d?e?[31m"
        );
    }

    #[test]
    fn long_text_is_cut_by_characters_not_bytes() {
        let long = "é".repeat(MAX_TEXT_CHARS + 10);
        assert_eq!(sanitize(&long).chars().count(), MAX_TEXT_CHARS);
    }

    #[test]
    fn plain_names_are_accepted() {
        assert!(is_plain("report ñ.txt"));
        assert!(!is_plain("a\nb"));
        assert!(!is_plain("a\u{202E}b"));
        assert!(!is_plain("\u{7f}"));
    }
}
