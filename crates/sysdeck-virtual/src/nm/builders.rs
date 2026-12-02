//! The profiles NetworkManager is given for each kind of virtual interface.

use super::{
    profiles::{NewProfile, Section},
    *,
};
use crate::model::{Secret, Tunnel, clean};

pub(super) fn text(value: &str) -> Variant<'static> {
    Variant::from(value.to_owned())
}

/// The bridge itself: its name and the default of taking an address from the network, as a
/// new connection to an interface does.
pub(super) fn bridge_profile(name: &str, stp: bool) -> NewProfile {
    let name = clean(name);
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&name)),
                ("type", text("bridge")),
                ("interface-name", text(&name)),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        ("bridge", Section::from([("stp", Variant::from(stp))])),
        ("ipv4", Section::from([("method", text("auto"))])),
        ("ipv6", Section::from([("method", text("auto"))])),
    ])
}

/// What makes the interface `member` a member of the bridge `master`.
pub(super) fn member_profile(master: &str, member: &str) -> NewProfile {
    let (master, member) = (clean(master), clean(member));
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&format!("{master} slave {member}"))),
                ("type", text("802-3-ethernet")),
                ("interface-name", text(&member)),
                ("master", text(&master)),
                ("slave-type", text("bridge")),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        ("802-3-ethernet", Section::new()),
    ])
}

/// A VLAN: its name, the interface it is on (by name) and its id. The headers are
/// reordered as the kernel does by default.
pub(super) fn vlan_profile(name: &str, parent: &str, id: u32) -> NewProfile {
    let (name, parent) = (clean(name), clean(parent));
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&name)),
                ("type", text("vlan")),
                ("interface-name", text(&name)),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        (
            "vlan",
            Section::from([
                ("parent", text(&parent)),
                ("id", Variant::from(id)),
                ("flags", Variant::from(1_u32)),
            ]),
        ),
        ("ipv4", Section::from([("method", text("auto"))])),
        ("ipv6", Section::from([("method", text("auto"))])),
    ])
}

/// A PPPoE connection: its name, the interface it goes over (by name) and who it logs in as.
/// The password is kept in the profile (flags 0), so nothing has to ask for it each time.
pub(super) fn pppoe_profile(
    name: &str,
    parent: &str,
    user: &str,
    password: Option<&Secret>,
    service: &str,
) -> NewProfile {
    let (name, parent) = (clean(name), clean(parent));
    let mut pppoe = Section::from([("parent", text(&parent)), ("username", text(user))]);
    if let Some(password) = password.filter(|p| !p.expose().is_empty()) {
        pppoe.insert("password", text(password.expose()));
        pppoe.insert("password-flags", Variant::from(0_u32));
    }
    if !service.is_empty() {
        pppoe.insert("service", text(service));
    }
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&name)),
                ("type", text("pppoe")),
                ("autoconnect", Variant::from(false)),
            ]),
        ),
        ("pppoe", pppoe),
        ("802-3-ethernet", Section::new()),
        ("ipv4", Section::from([("method", text("auto"))])),
        ("ipv6", Section::from([("method", text("auto"))])),
    ])
}

/// A tunnel of the kind `tunnel` from `local` to `remote` (an IPv4 address; for a VXLAN it
/// may be a group to join), over the interface `parent` if there is one. A tunnel is not
/// given addresses (`disabled`): they are set afterwards, as the two ends agree.
pub(super) fn tunnel_profile(
    tunnel: Tunnel,
    name: &str,
    parent: Option<&str>,
    local: &str,
    remote: &str,
    id: u32,
) -> NewProfile {
    let name = clean(name);
    let mut section = Section::new();
    let mut put = |key: &'static str, value: &str| {
        if !value.is_empty() {
            section.insert(key, text(value));
        }
    };
    put("local", local);
    put("remote", remote);
    put("parent", &parent.map(clean).unwrap_or_default());
    let (kind, name_of_section) = match tunnel {
        Tunnel::Vxlan => {
            section.insert("id", Variant::from(id));
            ("vxlan", "vxlan")
        }
        Tunnel::Gre | Tunnel::Ipip => {
            let mode = if tunnel == Tunnel::Gre { 2_u32 } else { 1 };
            section.insert("mode", Variant::from(mode));
            ("ip-tunnel", "ip-tunnel")
        }
    };
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&name)),
                ("type", text(kind)),
                ("interface-name", text(&name)),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        (name_of_section, section),
        ("ipv4", Section::from([("method", text("disabled"))])),
        ("ipv6", Section::from([("method", text("ignore"))])),
    ])
}
