//! The mount table, read for one thing: which device is mounted at an exact place.

use crate::host::Dev;

/// What a mount says that placement needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub dev: Dev,
    pub fstype: String,
}

/// The mount at **exactly** `at` (the topmost, if something was mounted over another); `None` if there
/// is none, and nothing else decides: `/var/lib` is not `/var/lib/libvirt`.
pub fn mount_at(table: &str, at: &str) -> Option<Mount> {
    table
        .lines()
        .filter_map(parse)
        .filter(|(place, _)| place == at)
        .map(|(_, mount)| mount)
        .next_back()
}

/// `36 35 98:0 /root /mnt rw,noatime master:1 - ext3 /dev/sda rw`: the device is the third word, the
/// place the fifth, the type the first after the lone `-`.
fn parse(line: &str) -> Option<(String, Mount)> {
    let words: Vec<&str> = line.split(' ').collect();
    let dev = Dev::parse(words.get(2)?)?;
    let place = unescape(words.get(4)?)?;
    let mut after = words
        .iter()
        .skip(6)
        .skip_while(|word| **word != "-")
        .skip(1);
    // The type and the source come after the dash: a line that ends before them is cut.
    let fstype = (*after.next()?).to_owned();
    after.next()?;
    Some((place, Mount { dev, fstype }))
}

/// The kernel writes a space, a tab, a newline and a backslash as `\040`, `\011`, `\012` and `\134`.
fn unescape(text: &str) -> Option<String> {
    let mut raw: Vec<u8> = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            raw.push(byte);
            continue;
        }
        let value = (0..3).try_fold(0u32, |sum, _| {
            let digit = char::from(bytes.next()?).to_digit(8)?;
            sum.checked_mul(8)?.checked_add(digit)
        })?;
        raw.push(u8::try_from(value).ok()?);
    }
    String::from_utf8(raw).ok()
}

#[cfg(test)]
mod tests;
