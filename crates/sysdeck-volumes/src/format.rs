//! Sizes for people.

const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];

/// `bytes` with a binary unit and one decimal, `1.5 GiB`; bytes alone have none.
pub fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A size typed by the user: a number with `K`, `M`, `G` or `T` (powers of 1024, with or
/// without an `iB` after), or `max` for `most`. `None` for anything else, zero or too big.
pub fn parse_size(text: &str, most: u64) -> Option<u64> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("max") {
        return Some(most);
    }
    let lower = text.to_ascii_lowercase();
    let lower = lower.strip_suffix("ib").unwrap_or(&lower);
    let (digits, unit) = match lower.chars().last()? {
        'k' => (&lower[..lower.len() - 1], 1_u64 << 10),
        'm' => (&lower[..lower.len() - 1], 1 << 20),
        'g' => (&lower[..lower.len() - 1], 1 << 30),
        't' => (&lower[..lower.len() - 1], 1 << 40),
        _ => (lower, 1),
    };
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let bytes = digits.parse::<u64>().ok()?.checked_mul(unit)?;
    (bytes > 0).then_some(bytes)
}

/// `text` cut or padded to `width` characters, with a `…` where it was cut.
pub fn fit(text: &str, width: usize) -> String {
    let length = text.chars().count();
    if length < width {
        format!("{text}{}", " ".repeat(width - length))
    } else {
        let kept: String = text.chars().take(width.saturating_sub(2)).collect();
        format!("{kept}\u{2026} ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_size_has_a_number_and_a_unit() {
        let most = 7 << 30;
        assert_eq!(parse_size("512M", most), Some(512 << 20));
        assert_eq!(parse_size(" 20g ", most), Some(20 << 30));
        assert_eq!(parse_size("1T", most), Some(1 << 40));
        assert_eq!(parse_size("4K", most), Some(4096));
        assert_eq!(parse_size("2GiB", most), Some(2 << 30));
        assert_eq!(parse_size("4096", most), Some(4096));
        assert_eq!(parse_size("max", most), Some(most));
        assert_eq!(parse_size("MAX", most), Some(most));
    }

    #[test]
    fn what_is_not_a_size_is_nothing() {
        for bad in [
            "",
            " ",
            "M",
            "0",
            "0G",
            "-5G",
            "1.5G",
            "5X",
            "G5",
            "5 G",
            "ten",
            "99999999999999999999G",
            "18446744073709551615T",
        ] {
            assert_eq!(parse_size(bad, 100), None, "{bad:?}");
        }
    }

    #[test]
    fn a_size_has_the_unit_it_fits() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(1023), "1023 B");
        assert_eq!(size(1024), "1.0 KiB");
        assert_eq!(size(1536), "1.5 KiB");
        assert_eq!(size(1 << 20), "1.0 MiB");
        assert_eq!(size(5 << 30), "5.0 GiB");
        assert_eq!(size(3 << 40), "3.0 TiB");
        assert_eq!(size(u64::MAX), "16384.0 PiB");
    }
}
