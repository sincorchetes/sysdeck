//! Text for the screen. What libvirt says is sanitized when it is read (`sysdeck-libvirt`); it is
//! cleaned again here so that no control character reaches the terminal whatever happens upstream.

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

/// Memory given in KiB: `512 MiB`, `8 GiB`, `1.5 GiB`; a multiple of the unit has no decimals.
pub fn memory(kib: u64) -> String {
    const MIB: u64 = 1024;
    const GIB: u64 = 1024 * 1024;
    const TIB: u64 = 1024 * 1024 * 1024;
    let (unit, name) = if kib >= TIB {
        (TIB, "TiB")
    } else if kib >= GIB {
        (GIB, "GiB")
    } else if kib >= MIB {
        (MIB, "MiB")
    } else {
        return format!("{kib} KiB");
    };
    if kib.is_multiple_of(unit) {
        format!("{} {name}", kib / unit)
    } else {
        format!("{:.1} {name}", kib as f64 / unit as f64)
    }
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
    }

    #[test]
    fn memory_uses_the_biggest_unit_and_decimals_only_when_needed() {
        assert_eq!(memory(512), "512 KiB");
        assert_eq!(memory(1023), "1023 KiB");
        assert_eq!(memory(1024), "1 MiB");
        assert_eq!(memory(512 * 1024), "512 MiB");
        assert_eq!(memory(1024 * 1024 - 1), "1024.0 MiB");
        assert_eq!(memory(1024 * 1024), "1 GiB");
        assert_eq!(memory(8 * 1024 * 1024), "8 GiB");
        assert_eq!(memory(1536 * 1024), "1.5 GiB");
        assert_eq!(memory(1024 * 1024 * 1024), "1 TiB");
        assert_eq!(memory(3 * 512 * 1024 * 1024), "1.5 TiB");
    }
}
