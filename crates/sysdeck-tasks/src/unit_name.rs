//! A unit's name as people read it. systemd escapes what a unit name cannot hold, so a
//! `-` in `app-gnome-session-manager.slice` is written `app-gnome\x2dsession\x2dmanager`
//! (a bare `-` means "inside" in a slice's name). The escaped form is what goes to
//! systemd; this is only for showing.

/// The name with each `\xHH` that stands for a printable ASCII character replaced by it.
/// Anything else is left as it is: a control character in a name must not reach the
/// terminal, and an escape that is not one stays visible.
pub fn pretty(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(at) = rest.find("\\x") {
        out.push_str(&rest[..at]);
        match printable(rest.get(at + 2..at + 4)) {
            Some(c) => {
                out.push(c);
                rest = &rest[at + 4..];
            }
            None => {
                out.push_str("\\x");
                rest = &rest[at + 2..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The character two hex digits stand for, if it is printable ASCII.
fn printable(hex: Option<&str>) -> Option<char> {
    let byte = u8::from_str_radix(hex?, 16).ok()?;
    (0x20..=0x7e).contains(&byte).then_some(char::from(byte))
}

#[cfg(test)]
mod tests;
