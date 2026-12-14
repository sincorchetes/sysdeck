//! What an app says about its item is untrusted: one line, no control characters nor the
//! marks that turn text around, and not without end.

/// The longest title or id kept.
pub const MOST: usize = 120;

pub fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(MOST)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_made_safe_and_short() {
        assert_eq!(clean("a\nb\u{1b}[0m\u{202e}c"), "ab[0mc");
        assert_eq!(clean(&"ñ".repeat(500)).chars().count(), MOST);
    }
}
