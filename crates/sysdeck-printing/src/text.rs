//! Text from cupsd is already sanitized by `sysdeck-ipp`; it is cleaned again here so that no
//! control character reaches the screen whatever happens upstream.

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

/// How long ago, from the seconds of its creation: `now`, `5m`, `3h`, `2d`. A time that is in
/// the future (the clocks differ) is `now`.
pub fn age(created: i64, now: i64) -> String {
    let secs = now.saturating_sub(created).max(0);
    match secs {
        0..60 => "now".to_owned(),
        60..3600 => format!("{}m", secs / 60),
        3600..86_400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

/// `12 KiB`, or `1.5 MiB` from 1024 KiB on.
pub fn size(kib: i32) -> String {
    let kib = kib.max(0);
    if kib < 1024 {
        format!("{kib} KiB")
    } else {
        format!("{:.1} MiB", f64::from(kib) / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_become_spaces_and_the_length_is_cut() {
        assert_eq!(clean("a\u{1b}[31mb\nc\u{7}", 100), "a [31mb c ");
        assert_eq!(clean("\u{9b}x\u{7f}", 100), " x ");
        assert_eq!(clean("abcdef", 3), "abc");
        assert_eq!(clean("abc", 3), "abc");
    }

    #[test]
    fn a_fitted_text_has_exactly_the_width() {
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(fit("abcdef", 4), "abcd");
        assert_eq!(fit("é\u{0}", 3), "é  ");
    }

    #[test]
    fn an_age_uses_the_largest_unit_that_fits() {
        for (secs, want) in [
            (0, "now"),
            (59, "now"),
            (60, "1m"),
            (3599, "59m"),
            (3600, "1h"),
            (86_399, "23h"),
            (86_400, "1d"),
            (200_000, "2d"),
            (-30, "now"),
        ] {
            assert_eq!(age(1_000, 1_000 + secs), want, "{secs}");
        }
        assert!(age(i64::MIN, 5).ends_with('d'));
    }

    #[test]
    fn a_size_is_in_kib_or_mib() {
        assert_eq!(size(0), "0 KiB");
        assert_eq!(size(1023), "1023 KiB");
        assert_eq!(size(1024), "1.0 MiB");
        assert_eq!(size(1536), "1.5 MiB");
        assert_eq!(size(-5), "0 KiB");
    }
}
