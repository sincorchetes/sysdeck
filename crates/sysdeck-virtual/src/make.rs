//! What makes a bridge or a VLAN acceptable: its name, its id and how many interfaces it
//! has. Checked when the user asks for it and again before anything is sent to
//! NetworkManager.

use crate::model::Tunnel;

/// Longest name of a network interface in Linux.
pub const MAX_NAME: usize = 15;
/// Most interfaces in one bridge.
pub const MAX_MEMBERS: usize = 16;
/// The ids a VLAN can have (0 and 4095 are reserved).
pub const VLAN_IDS: std::ops::RangeInclusive<u32> = 1..=4094;

/// Why a bridge or a VLAN was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Empty, too long, or with characters an interface name cannot have.
    BadName,
    /// An interface with that name exists already.
    NameTaken,
    NoMembers,
    TooManyMembers,
    BadId,
    /// A name of a connection is empty, too long or has control characters.
    BadLabel,
    /// A user name is empty.
    NoUser,
    /// A user, password or service is too long or has control characters.
    BadText,
    /// An address that is not a usable IPv4 one for this end of a tunnel.
    BadAddress,
    /// A GRE or IPIP tunnel has no other end to go to.
    NoRemote,
    /// A VXLAN id outside the 24 bits it has.
    BadVni,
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

fn name_free(name: &str, taken: &[String]) -> Result<(), Refusal> {
    if !valid_name(name) {
        return Err(Refusal::BadName);
    }
    if taken.iter().any(|used| used == name) {
        return Err(Refusal::NameTaken);
    }
    Ok(())
}

/// Checks a bridge: `taken` are the names already in use.
pub fn check_bridge(name: &str, members: usize, taken: &[String]) -> Result<(), Refusal> {
    name_free(name, taken)?;
    match members {
        0 => Err(Refusal::NoMembers),
        1..=MAX_MEMBERS => Ok(()),
        _ => Err(Refusal::TooManyMembers),
    }
}

/// Checks a VLAN.
pub fn check_vlan(name: &str, id: u32, taken: &[String]) -> Result<(), Refusal> {
    name_free(name, taken)?;
    if VLAN_IDS.contains(&id) {
        Ok(())
    } else {
        Err(Refusal::BadId)
    }
}

/// Longest name of a connection, and longest user, password or service.
pub const MAX_LABEL: usize = 32;
pub const MAX_TEXT: usize = 64;

fn plain(text: &str, longest: usize) -> bool {
    text.chars().count() <= longest && !text.chars().any(char::is_control)
}

/// Checks a PPPoE connection: its name (which is not the name of an interface), who it logs
/// in as and the rest of what it says. `taken` are the names of connections in use.
pub fn check_pppoe(
    name: &str,
    user: &str,
    password: &str,
    service: &str,
    taken: &[String],
) -> Result<(), Refusal> {
    if name.is_empty() || !plain(name, MAX_LABEL) {
        return Err(Refusal::BadLabel);
    }
    if taken.iter().any(|used| used == name) {
        return Err(Refusal::NameTaken);
    }
    if user.is_empty() {
        return Err(Refusal::NoUser);
    }
    if ![user, password, service].iter().all(|t| plain(t, MAX_TEXT)) {
        return Err(Refusal::BadText);
    }
    Ok(())
}

/// The ids a VXLAN can have (0 is reserved).
pub const VNIS: std::ops::RangeInclusive<u32> = 1..=16_777_215;

/// Whether `text` is an IPv4 address a machine can be at: not the unspecified one, loopback
/// or broadcast, and multicast only where `multicast` says (the group a VXLAN joins).
fn usable(text: &str, multicast: bool) -> bool {
    text.parse::<std::net::Ipv4Addr>().is_ok_and(|a| {
        !a.is_unspecified()
            && !a.is_loopback()
            && !a.is_broadcast()
            && (multicast || !a.is_multicast())
    })
}

/// Checks a tunnel: its name, the address it starts from (optional) and the other end
/// (needed by GRE and IPIP, optional for a VXLAN, whose `id` must be one it can have).
pub fn check_tunnel(
    tunnel: Tunnel,
    name: &str,
    local: &str,
    remote: &str,
    id: u32,
    taken: &[String],
) -> Result<(), Refusal> {
    name_free(name, taken)?;
    let vxlan = tunnel == Tunnel::Vxlan;
    if !local.is_empty() && !usable(local, false) {
        return Err(Refusal::BadAddress);
    }
    if remote.is_empty() {
        if !vxlan {
            return Err(Refusal::NoRemote);
        }
    } else if !usable(remote, vxlan) {
        return Err(Refusal::BadAddress);
    }
    if vxlan && !VNIS.contains(&id) {
        return Err(Refusal::BadVni);
    }
    Ok(())
}

/// The name a VLAN gets when none is chosen: the interface it is on and its id.
pub fn default_vlan_name(parent: &str, id: u32) -> String {
    format!("{parent}.{id}")
}

#[cfg(test)]
mod tests;
