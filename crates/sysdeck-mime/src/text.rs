//! Text that came from a file is not trusted: no control characters, and not longer than it
//! should be.

/// The most characters of a name, a description or an error that are drawn.
pub const MOST: usize = 200;

/// `text` with every control character as a space, cut to `most` characters.
pub fn clean(text: &str, most: usize) -> String {
    text.chars()
        .take(most)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `text` cleaned and cut to `width` characters, then padded with spaces up to it.
pub fn fit(text: &str, width: usize) -> String {
    let mut fitted = clean(text, width);
    let missing = width.saturating_sub(fitted.chars().count());
    fitted.extend(std::iter::repeat_n(' ', missing));
    fitted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_become_spaces_and_the_length_is_cut() {
        assert_eq!(clean("a\u{1b}[31mb\nc\u{7}", 100), "a [31mb c ");
        assert_eq!(clean("abcdef", 3), "abc");
        assert_eq!(clean("abc", 3), "abc");
    }

    #[test]
    fn a_fitted_text_has_exactly_the_width() {
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(fit("abcdef", 4), "abcd");
        assert_eq!(fit("é\u{0}", 3), "é  ");
    }
}
