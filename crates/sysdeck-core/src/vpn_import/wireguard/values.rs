//! Checking the values of a WireGuard file.

/// Whether the text is a WireGuard key: 32 bytes in base64, which is 43 characters whose
/// last one has its two spare bits at zero, and a `=`.
pub(in crate::vpn_import) fn is_key(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 44
        && bytes.get(43) == Some(&b'=')
        && bytes
            .iter()
            .take(43)
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
        && matches!(
            bytes.get(42).copied().unwrap_or(0),
            b'A' | b'E'
                | b'I'
                | b'M'
                | b'Q'
                | b'U'
                | b'Y'
                | b'c'
                | b'g'
                | b'k'
                | b'o'
                | b's'
                | b'w'
                | b'0'
                | b'4'
                | b'8'
        )
}

/// `host:port` or `[address]:port`, with a host that is only characters a host has.
pub(super) fn is_endpoint(text: &str) -> bool {
    let Some((host, port)) = text.rsplit_once(':') else {
        return false;
    };
    is_host(host) && port.parse::<u16>().is_ok_and(|p| p != 0)
}

/// A host name or address, optionally in brackets, with only characters a host has.
pub(in crate::vpn_import) fn is_host(host: &str) -> bool {
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let host_chars = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':');
    !host.is_empty() && host.len() <= 253 && host.bytes().all(host_chars)
}

pub(in crate::vpn_import) fn number(
    text: &str,
    range: std::ops::RangeInclusive<u32>,
) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    digits
        .then(|| text.parse().ok())
        .flatten()
        .filter(|n| range.contains(n))
}

pub(super) fn items(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
}
