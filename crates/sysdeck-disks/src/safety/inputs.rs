//! Validation of filesystem labels and human-entered byte sizes (`512M`, `20G`, `max`).

use crate::model::{ALIGN, FsKind, MIN_GAP};

pub fn valid_label(fs: FsKind, label: &str) -> bool {
    if label.is_empty() {
        return true;
    }
    if label.chars().count() > fs.max_label() || label.len() > fs.max_label() * 4 {
        return false;
    }
    if label.chars().any(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '"' | '*' | '?' | '<' | '>' | '|')
    }) {
        return false;
    }
    !(fs == FsKind::Vfat && (!label.is_ascii() || label.len() > 11))
}

pub fn parse_size_bytes(input: &str, max_bytes: u64) -> Option<u64> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("max") {
        return (max_bytes >= MIN_GAP).then_some(max_bytes);
    }
    let lower = trimmed.to_ascii_lowercase();
    let (digits, mult) = if let Some(n) = lower
        .strip_suffix("gib")
        .or_else(|| lower.strip_suffix('g'))
    {
        (n.trim(), 1024 * 1024 * 1024_u64)
    } else {
        let n = lower
            .strip_suffix("mib")
            .or_else(|| lower.strip_suffix('m'))?;
        (n.trim(), 1024 * 1024_u64)
    };
    let raw = digits.parse::<u64>().ok()?.checked_mul(mult)?;
    if raw > max_bytes {
        return None;
    }
    let aligned = if raw == max_bytes {
        max_bytes
    } else {
        raw & !(ALIGN - 1)
    };
    (aligned >= MIN_GAP && aligned <= max_bytes).then_some(aligned)
}
