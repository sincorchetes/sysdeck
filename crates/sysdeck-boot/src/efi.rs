//! EFI variables, as the kernel shows them: world-readable files that begin with four bytes of
//! attributes. Read only, bounded, and everything in them is untrusted.

use std::{fs::File, io::Read, path::Path};

pub const DIR: &str = "sys/firmware/efi/efivars";
/// The firmware's own variables, the Boot Loader Interface, the signature databases and shim.
pub const GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
pub const LOADER: &str = "4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";
pub const DATABASE: &str = "d719b2cb-3d3a-4596-a3bc-dad00e67656f";
pub const SHIM: &str = "605dab50-e046-4300-abb6-3dd810dd8b23";

const MAX_VARIABLE: u64 = 128 * 1024;
const MAX_TEXT: usize = 200;
const MAX_ENTRIES: usize = 64;
const MAX_SIGNATURES: usize = 4096;

/// One of the firmware's own boot entries (`Boot####`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub number: u16,
    pub title: String,
    pub active: bool,
}

/// The boot variables of the firmware.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Menu {
    /// In the order the firmware tries them; those not in the order come last.
    pub entries: Vec<Entry>,
    pub order: Vec<u16>,
    pub current: Option<u16>,
    pub next: Option<u16>,
    pub timeout: Option<u16>,
}

/// How many signatures each database of Secure Boot holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keys {
    pub platform: usize,
    pub exchange: usize,
    pub allowed: usize,
    pub forbidden: usize,
    /// Whether shim keeps a list of the machine owner's keys.
    pub owner_list: bool,
}

pub fn variable(root: &Path, name: &str, space: &str) -> Option<Vec<u8>> {
    let path = root.join(DIR).join(format!("{name}-{space}"));
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut found = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_VARIABLE)
        .read_to_end(&mut found)
        .ok()?;
    found.get(4..).map(<[u8]>::to_vec)
}

pub fn clean(text: impl Iterator<Item = char>) -> String {
    text.filter(|c| !c.is_control()).take(MAX_TEXT).collect()
}

/// UTF-16 text up to its terminating zero.
pub fn utf16(bytes: &[u8]) -> String {
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0);
    clean(char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)))
}

fn numbers(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take(MAX_ENTRIES)
        .collect()
}

fn number(root: &Path, name: &str) -> Option<u16> {
    numbers(&variable(root, name, GLOBAL)?).first().copied()
}

/// An `EFI_LOAD_OPTION`: attributes (4), length of the path list (2), the title, the path.
fn entry(root: &Path, number: u16) -> Option<Entry> {
    let value = variable(root, &format!("Boot{number:04X}"), GLOBAL)?;
    let attributes = value.first()?;
    let title = utf16(value.get(6..)?);
    Some(Entry {
        number,
        title,
        active: attributes & 1 == 1,
    })
}

/// The numbers of the `Boot####` variables there are.
fn present(root: &Path) -> Vec<u16> {
    let Ok(files) = std::fs::read_dir(root.join(DIR)) else {
        return vec![];
    };
    let suffix = format!("-{GLOBAL}");
    let mut found: Vec<u16> = files
        .flatten()
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let digits = name.strip_suffix(&suffix)?.strip_prefix("Boot")?;
            let hex = digits.len() == 4 && digits.chars().all(|c| c.is_ascii_hexdigit());
            u16::from_str_radix(digits, 16).ok().filter(|_| hex)
        })
        .take(MAX_ENTRIES)
        .collect();
    found.sort_unstable();
    found
}

pub fn menu(root: &Path) -> Menu {
    let order = variable(root, "BootOrder", GLOBAL)
        .map(|v| numbers(&v))
        .unwrap_or_default();
    let others = present(root).into_iter().filter(|n| !order.contains(n));
    let entries = order
        .iter()
        .copied()
        .chain(others)
        .take(MAX_ENTRIES)
        .filter_map(|n| entry(root, n))
        .collect();
    Menu {
        entries,
        current: number(root, "BootCurrent"),
        next: number(root, "BootNext"),
        timeout: number(root, "Timeout"),
        order,
    }
}

/// The signatures in a run of `EFI_SIGNATURE_LIST`s: a type (16 bytes), the size of the list,
/// of its header and of each signature (4 bytes each), the header and the signatures.
fn signatures(mut bytes: &[u8]) -> usize {
    let word = |b: &[u8], at: usize| {
        let four: Option<[u8; 4]> = b.get(at..at + 4).and_then(|s| s.try_into().ok());
        four.map(|f| u32::from_le_bytes(f) as usize)
    };
    let mut count = 0;
    while let (Some(list), Some(header), Some(each)) =
        (word(bytes, 16), word(bytes, 20), word(bytes, 24))
    {
        let body = list.checked_sub(28 + header);
        let (Some(body), true) = (body, list <= bytes.len() && each > 0) else {
            break;
        };
        count += body / each;
        bytes = &bytes[list..];
    }
    count.min(MAX_SIGNATURES)
}

pub fn keys(root: &Path) -> Keys {
    let count = |name, space| variable(root, name, space).map_or(0, |v| signatures(&v));
    Keys {
        platform: count("PK", GLOBAL),
        exchange: count("KEK", GLOBAL),
        allowed: count("db", DATABASE),
        forbidden: count("dbx", DATABASE),
        owner_list: variable(root, "MokListRT", SHIM).is_some(),
    }
}

#[cfg(test)]
pub mod tests;
