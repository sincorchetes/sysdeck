// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a compositor says in words is cut before it is kept.

/// `text` cut to at most `most` bytes, at the end of a letter: a letter is never split.
pub fn cut(mut text: String, most: usize) -> String {
    let end = text
        .char_indices()
        .map(|(start, letter)| start.saturating_add(letter.len_utf8()))
        .take_while(|end| *end <= most)
        .last()
        .unwrap_or(0);
    text.truncate(end);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_at_the_end_of_the_last_letter_that_fits() {
        assert_eq!(cut("abc".into(), 255), "abc");
        assert_eq!(cut("abcdef".into(), 3), "abc");
        assert_eq!(cut("aéb".into(), 2), "a");
        assert_eq!(cut("aéb".into(), 3), "aé");
        assert_eq!(cut("é".into(), 1), "");
        assert_eq!(cut(String::new(), 4), "");
        assert_eq!(cut("abc".into(), 0), "");
    }
}
