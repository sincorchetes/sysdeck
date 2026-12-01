//! What makes a bond acceptable: its name, its mode and how many interfaces it has. Checked
//! when the user asks for it and again before anything is sent to NetworkManager.

/// The modes a bond can work in, in the order the form cycles through them.
pub const MODES: [&str; 7] = [
    "balance-rr",
    "active-backup",
    "balance-xor",
    "broadcast",
    "802.3ad",
    "balance-tlb",
    "balance-alb",
];

/// The mode taken when none is chosen: one interface works and the others wait, which
/// needs nothing of the switch.
pub const DEFAULT_MODE: &str = "active-backup";

/// Longest name of a network interface in Linux.
pub const MAX_NAME: usize = 15;
/// Most interfaces in one bond.
pub const MAX_MEMBERS: usize = 8;

/// Why a bond was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Empty, too long, or with characters an interface name cannot have.
    BadName,
    /// An interface or a bond with that name exists already.
    NameTaken,
    BadMode,
    NoMembers,
    TooManyMembers,
}

/// Whether `name` can be the name of an interface: letters, digits, `_`, `-` and `.`, up
/// to 15 characters, and not `.` or `..`. Narrower than Linux allows on purpose: the name
/// ends up in a profile and in what is shown.
pub fn valid_name(name: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.');
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name != "."
        && name != ".."
        && name.bytes().all(allowed)
}

/// Checks a bond: `taken` are the names already in use.
pub fn check(name: &str, mode: &str, members: usize, taken: &[String]) -> Result<(), Refusal> {
    if !valid_name(name) {
        return Err(Refusal::BadName);
    }
    if taken.iter().any(|used| used == name) {
        return Err(Refusal::NameTaken);
    }
    if !MODES.contains(&mode) {
        return Err(Refusal::BadMode);
    }
    match members {
        0 => Err(Refusal::NoMembers),
        1..=MAX_MEMBERS => Ok(()),
        _ => Err(Refusal::TooManyMembers),
    }
}

#[cfg(test)]
mod tests;
