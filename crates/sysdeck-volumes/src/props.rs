//! Reading the properties of the objects UDisks2 describes. What it says is data of the
//! system (names, labels of disks that anyone may have written): it is cleaned of control
//! characters and cut, a property of an unexpected type is skipped, and nothing panics.

use std::collections::HashMap;

use zbus::{OwnedObjectPath, OwnedVariant};

pub type Properties = HashMap<String, OwnedVariant>;
pub type Interfaces = HashMap<String, Properties>;
pub type Objects = HashMap<OwnedObjectPath, Interfaces>;

/// Longest text taken from a property.
pub const MAX_TEXT: usize = 128;
/// What UDisks2 says went wrong may be long, and its last words are the ones that help.
pub const MAX_ERROR: usize = 480;
/// Most items taken from a list property.
pub const MAX_LIST: usize = 64;

pub const ROOT: &str = "/org/freedesktop/UDisks2";
/// Where the manager of UDisks2 is: the object that makes arrays and volume groups.
pub const MANAGER: &str = "/org/freedesktop/UDisks2/Manager";
pub const BLOCK_PREFIX: &str = "/org/freedesktop/UDisks2/block_devices/";
pub const RAID_PREFIX: &str = "/org/freedesktop/UDisks2/mdraid/";

pub fn valid_block_path(path: &str) -> bool {
    path.starts_with(BLOCK_PREFIX) && path.len() > BLOCK_PREFIX.len()
}

pub fn valid_raid_path(path: &str) -> bool {
    path.starts_with(RAID_PREFIX) && path.len() > RAID_PREFIX.len()
}

/// `text` without control characters, at most `MAX_TEXT` characters.
pub fn clean(text: &str) -> String {
    clean_to(text, MAX_TEXT)
}

/// `text` without control characters, at most `most` characters.
pub fn clean_to(text: &str, most: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(most)
        .collect()
}

pub fn str_prop(p: &Properties, k: &str) -> String {
    p.get(k)
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .map(clean)
        .unwrap_or_default()
}

pub fn bool_prop(p: &Properties, k: &str) -> bool {
    p.get(k)
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

pub fn u32_prop(p: &Properties, k: &str) -> Option<u32> {
    p.get(k).and_then(|v| v.downcast_ref::<u32>().ok())
}

pub fn u64_prop(p: &Properties, k: &str) -> Option<u64> {
    p.get(k).and_then(|v| v.downcast_ref::<u64>().ok())
}

pub fn f64_prop(p: &Properties, k: &str) -> Option<f64> {
    p.get(k).and_then(|v| v.downcast_ref::<f64>().ok())
}

/// An object path property, `None` for `/` (UDisks2's way to say nothing).
pub fn obj_prop(p: &Properties, k: &str) -> Option<String> {
    let path = OwnedObjectPath::try_from(p.get(k)?.clone()).ok()?;
    let s = path.as_str();
    (s != "/" && !s.is_empty()).then(|| s.to_owned())
}

fn cstr_bytes(bytes: &[u8]) -> String {
    let slice = bytes.split(|b| *b == 0).next().unwrap_or(bytes);
    clean(&String::from_utf8_lossy(slice))
}

/// A NUL-terminated byte string (`ay`), as UDisks2 writes device names and paths.
pub fn cstr_prop(p: &Properties, k: &str) -> String {
    p.get(k)
        .and_then(|v| Vec::<u8>::try_from(v.clone()).ok())
        .map(|b| cstr_bytes(&b))
        .unwrap_or_default()
}

/// A list of NUL-terminated byte strings (`aay`), without the empty ones.
pub fn cstr_list_prop(p: &Properties, k: &str) -> Vec<String> {
    p.get(k)
        .and_then(|v| Vec::<Vec<u8>>::try_from(v.clone()).ok())
        .unwrap_or_default()
        .into_iter()
        .take(MAX_LIST)
        .map(|b| cstr_bytes(&b))
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
