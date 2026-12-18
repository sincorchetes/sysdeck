//! Turns what NetworkManager answers into the panel's own model.
//!
//! Everything in the answer is untrusted: names are chosen by whoever made the interface or
//! saved the profile. So text is cleaned, counts are bounded, and a property of the wrong
//! type is left out, never a panic.

use std::collections::HashMap;

use zbus::{Array, ObjectPath, OwnedVariant, Variant};

use crate::model::{Base, Candidate, Kind, Link, LinkState, Member, MemberProfile, Profile, clean};

pub type Properties = HashMap<String, OwnedVariant>;
/// What a saved profile holds, by section (`connection`, `vlan`...).
pub type Settings = HashMap<String, Properties>;

/// Most interfaces and saved profiles looked at: each is a call.
pub const MAX_DEVICES: usize = 64;
pub const MAX_PROFILES: usize = 512;
/// Most interfaces read from the members of a bridge or a bond.
pub const MAX_SLAVES: usize = 64;

const DEVICE_TYPE_ETHERNET: u32 = 1;
const DEVICE_TYPE_BOND: u32 = 10;
const DEVICE_TYPE_VLAN: u32 = 11;
const DEVICE_TYPE_BRIDGE: u32 = 13;
const DEVICE_TYPE_PPP: u32 = 23;
const DEVICE_TYPE_IP_TUNNEL: u32 = 17;
const DEVICE_TYPE_VXLAN: u32 = 19;
/// `Mode` of an IP tunnel in NetworkManager.
const MODE_IPIP: u32 = 1;
const MODE_GRE: u32 = 2;

fn number<T>(properties: &Properties, name: &str) -> Option<T>
where
    T: for<'a> TryFrom<&'a Variant<'a>, Error = zbus::Error>,
{
    properties.get(name)?.downcast_ref::<T>().ok()
}

fn text<'a>(properties: &'a Properties, name: &str) -> Option<&'a str> {
    properties.get(name)?.downcast_ref::<&str>().ok()
}

/// A property that is an object path, or the empty string when it is not one.
pub fn path(properties: &Properties, name: &str) -> String {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<ObjectPath>().ok())
        .map(|path| path.to_string())
        .unwrap_or_default()
}

/// The paths in a list of object paths (`Slaves`), cut at the limit.
pub fn slaves(properties: &Properties) -> Vec<String> {
    let Some(list) = properties
        .get("Slaves")
        .and_then(|value| value.downcast_ref::<Array>().ok())
    else {
        return vec![];
    };
    list.iter()
        .take(MAX_SLAVES)
        .filter_map(|item| item.downcast_ref::<ObjectPath>().ok())
        .map(|path| path.to_string())
        .collect()
}

fn link_state(code: u32) -> LinkState {
    match code {
        30 | 110 | 120 => LinkState::Disconnected,
        40..=90 => LinkState::Connecting,
        100 => LinkState::Connected,
        _ => LinkState::Unavailable,
    }
}

/// The kind of virtual interface a device is, if it is one.
pub fn kind(device: &Properties) -> Option<Kind> {
    match number::<u32>(device, "DeviceType")? {
        DEVICE_TYPE_BRIDGE => Some(Kind::Bridge),
        DEVICE_TYPE_VLAN => Some(Kind::Vlan),
        DEVICE_TYPE_PPP => Some(Kind::Pppoe),
        // What kind of tunnel it is says its own interface: see [`link`].
        DEVICE_TYPE_IP_TUNNEL => Some(Kind::Gre),
        DEVICE_TYPE_VXLAN => Some(Kind::Vxlan),
        _ => None,
    }
}

/// The interface, if it is a bridge or a VLAN. `specific` is what its own interface
/// (`Device.Bridge`, `Device.Vlan`) says; the members and the parent are read apart.
pub fn link(path: &str, device: &Properties, specific: &Properties) -> Option<Link> {
    let kind = match kind(device)? {
        // A tunnel is of the kind its mode says; one of another kind (SIT, VTI...) is left out.
        Kind::Gre => match number::<u32>(specific, "Mode")? {
            MODE_GRE => Kind::Gre,
            MODE_IPIP => Kind::Ipip,
            _ => return None,
        },
        other => other,
    };
    let mut link = Link::new(path, &clean(text(device, "Interface").unwrap_or("")), kind);
    link.state = link_state(number(device, "State").unwrap_or(0));
    link.mac = clean(text(specific, "HwAddress").unwrap_or(""));
    link.vlan_id = number::<u32>(specific, "VlanId").or(number(specific, "Id"));
    link.local = clean(text(specific, "Local").unwrap_or(""));
    link.remote = clean(
        text(specific, "Remote")
            .or(text(specific, "Group"))
            .unwrap_or(""),
    );
    Some(link)
}

/// The interface, if it is one a bridge or a VLAN can be made of.
pub fn candidate(path: &str, device: &Properties) -> Option<Candidate> {
    let base = match number::<u32>(device, "DeviceType")? {
        DEVICE_TYPE_ETHERNET => Base::Wired,
        DEVICE_TYPE_BOND => Base::Bond,
        DEVICE_TYPE_BRIDGE => Base::Bridge,
        _ => return None,
    };
    let name = clean(text(device, "Interface").unwrap_or(""));
    (!name.is_empty()).then(|| Candidate {
        member: Member {
            name,
            path: path.to_owned(),
        },
        base,
        taken: false,
    })
}

/// Where the IP configuration of an interface is (`Ip4Config` or `Ip6Config`), or empty
/// when it has none.
pub fn ip_config_path(device: &Properties, property: &str) -> String {
    let found = path(device, property);
    if found == "/" { String::new() } else { found }
}

/// The kind a saved profile is of and the section that holds what is particular to it.
fn profile_kind(connection: &Properties, settings: &Settings) -> Option<(Kind, &'static str)> {
    Some(match text(connection, "type")? {
        "bridge" => (Kind::Bridge, "bridge"),
        "vlan" => (Kind::Vlan, "vlan"),
        "pppoe" => (Kind::Pppoe, "pppoe"),
        "vxlan" => (Kind::Vxlan, "vxlan"),
        "ip-tunnel" => match number::<u32>(settings.get("ip-tunnel")?, "mode")? {
            MODE_GRE => (Kind::Gre, "ip-tunnel"),
            MODE_IPIP => (Kind::Ipip, "ip-tunnel"),
            _ => return None,
        },
        _ => return None,
    })
}

/// A saved bridge, VLAN, PPPoE or tunnel profile, if it is one. A PPPoE connection is known
/// by its name: the device it makes (`ppp0`) is not the name of anything saved.
pub fn profile(path: &str, settings: &Settings) -> Option<Profile> {
    let connection = settings.get("connection")?;
    let (kind, section) = profile_kind(connection, settings)?;
    let key = if kind == Kind::Pppoe {
        "id"
    } else {
        "interface-name"
    };
    let interface = clean(text(connection, key)?);
    if interface.is_empty() {
        return None;
    }
    let section = settings.get(section);
    let read = |name: &str| {
        section
            .and_then(|s| text(s, name))
            .map(clean)
            .unwrap_or_default()
    };
    Some(Profile {
        kind,
        path: path.to_owned(),
        interface,
        parent: section.and_then(|v| text(v, "parent")).map(clean),
        vlan_id: section.and_then(|v| number(v, "id")),
        user: read("username"),
        local: read("local"),
        remote: read("remote"),
        uuid: uuid(connection),
    })
}

/// A saved profile that makes an interface a member of a bridge, if it is one.
pub fn member_profile(path: &str, settings: &Settings) -> Option<MemberProfile> {
    let connection = settings.get("connection")?;
    if text(connection, "slave-type") != Some("bridge") {
        return None;
    }
    Some(MemberProfile {
        path: path.to_owned(),
        interface: text(connection, "interface-name").map(clean),
        master: master(settings)?,
        uuid: uuid(connection),
    })
}

/// The uuid of a profile, which stays with it when its object path is handed out again.
fn uuid(connection: &Properties) -> Option<String> {
    text(connection, "uuid").map(str::to_owned)
}

/// The `master` a profile makes its interface a member of, if it has one.
pub fn master(settings: &Settings) -> Option<String> {
    let connection = settings.get("connection")?;
    text(connection, "master")
        .filter(|m| !m.is_empty())
        .map(clean)
}

#[cfg(test)]
mod tests;
