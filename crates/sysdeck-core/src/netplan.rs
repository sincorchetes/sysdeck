//! What sysdeck may change in netplan's configuration, and how it crosses D-Bus. The panel and
//! `sysdeck-netd` check against this: the service takes no path and no YAML from its caller.

use crate::netconf::IpConfig;

mod wire;

pub use wire::{decode_ip, encode_ip};

/// How long a change waits to be confirmed before it is undone, in seconds.
pub const CONFIRM_SECONDS: u32 = 60;
pub const MAX_MEMBERS: usize = 8;
pub const BOND_MODES: [&str; 7] = [
    "balance-rr",
    "active-backup",
    "balance-xor",
    "broadcast",
    "802.3ad",
    "balance-tlb",
    "balance-alb",
];

/// The part of netplan's configuration an interface is declared in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Ethernet,
    Wifi,
    Vlan,
    Bridge,
    Bond,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Ethernet,
        Section::Wifi,
        Section::Vlan,
        Section::Bridge,
        Section::Bond,
    ];

    /// Its key under `network`.
    pub fn key(self) -> &'static str {
        match self {
            Section::Ethernet => "ethernets",
            Section::Wifi => "wifis",
            Section::Vlan => "vlans",
            Section::Bridge => "bridges",
            Section::Bond => "bonds",
        }
    }

    /// Whether netplan makes the interface, so removing its declaration removes it.
    pub fn is_virtual(self) -> bool {
        matches!(self, Section::Vlan | Section::Bridge | Section::Bond)
    }
}

/// One declared interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    pub name: String,
    pub section: Section,
    /// The name of the file that declares it, not its path.
    pub file: String,
    pub enabled: bool,
    /// The members of a bridge or bond, or the interface a VLAN is on.
    pub over: Vec<String>,
    pub ip: IpConfig,
}

/// A name the kernel takes for an interface.
pub fn is_interface(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 15
        && !name.starts_with(['-', '.'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    SetIp(String, Box<IpConfig>),
    SetEnabled(String, bool),
    AddVlan {
        name: String,
        link: String,
        id: u16,
    },
    AddBridge {
        name: String,
        members: Vec<String>,
    },
    AddBond {
        name: String,
        mode: String,
        members: Vec<String>,
    },
    Delete(String),
}

/// The names of the seven words of one family of an IP setting, in their order (`wire.rs`).
const IP_FIELDS: [&str; 7] = [
    "method",
    "addresses",
    "gateway",
    "dns",
    "routes",
    "ignore-auto-dns",
    "never-default",
];

fn name(text: &str) -> Option<String> {
    is_interface(text).then(|| text.to_owned())
}

fn members(words: &[String]) -> Option<Vec<String>> {
    let found: Vec<String> = words.iter().map(|w| name(w)).collect::<Option<_>>()?;
    let mut unique = found.clone();
    unique.sort();
    unique.dedup();
    (!found.is_empty() && found.len() <= MAX_MEMBERS && unique.len() == found.len())
        .then_some(found)
}

impl Change {
    /// The interface the change is about.
    pub fn name(&self) -> &str {
        match self {
            Change::SetIp(name, _) | Change::SetEnabled(name, _) | Change::Delete(name) => name,
            Change::AddVlan { name, .. }
            | Change::AddBridge { name, .. }
            | Change::AddBond { name, .. } => name,
        }
    }

    /// A word and its arguments, as it crosses D-Bus.
    pub fn encode(&self) -> (&'static str, Vec<String>) {
        match self {
            Change::SetIp(name, ip) => {
                let mut words = vec![name.clone()];
                words.extend(encode_ip(ip));
                ("set-ip", words)
            }
            Change::SetEnabled(name, on) => {
                let word = if *on { "on" } else { "off" };
                ("set-enabled", vec![name.clone(), word.to_owned()])
            }
            Change::AddVlan { name, link, id } => {
                ("add-vlan", vec![name.clone(), link.clone(), id.to_string()])
            }
            Change::AddBridge { name, members } => {
                let mut words = vec![name.clone()];
                words.extend(members.clone());
                ("add-bridge", words)
            }
            Change::AddBond {
                name,
                mode,
                members,
            } => {
                let mut words = vec![name.clone(), mode.clone()];
                words.extend(members.clone());
                ("add-bond", words)
            }
            Change::Delete(name) => ("delete", vec![name.clone()]),
        }
    }

    /// What the change writes, all of it, for the question of polkit and the journal: what the
    /// user authorizes is what is changed (finding A-20 of the audit of 2026-12-29). The settings
    /// of an address are named, one family after the other; an empty one is `-`.
    pub fn described(&self) -> String {
        let (verb, words) = self.encode();
        let shown = |word: &String| {
            if word.is_empty() {
                "-".to_owned()
            } else {
                word.clone()
            }
        };
        let rest: Vec<String> = match self {
            Change::SetIp(..) => {
                let fields = IP_FIELDS.iter().cycle();
                let families = ["v4", "v6"].iter().flat_map(|f| [*f; IP_FIELDS.len()]);
                words
                    .iter()
                    .skip(1)
                    .zip(fields.zip(families))
                    .map(|(word, (field, family))| format!("{family} {field} {}", shown(word)))
                    .collect()
            }
            _ => words.iter().skip(1).map(shown).collect(),
        };
        let mut line = format!("{verb} {}", self.name());
        for part in rest {
            line.push(' ');
            line.push_str(&part);
        }
        line
    }

    /// `None` unless every part is something sysdeck would ask for.
    pub fn decode(verb: &str, words: &[String]) -> Option<Self> {
        let first = name(words.first()?)?;
        let rest = words.get(1..)?;
        match (verb, rest) {
            ("set-ip", _) => Some(Change::SetIp(first, Box::new(decode_ip(rest)?))),
            ("set-enabled", [word]) if word == "on" || word == "off" => {
                Some(Change::SetEnabled(first, word == "on"))
            }
            ("add-vlan", [link, id]) => {
                let id = id.parse().ok().filter(|id| (1..=4094).contains(id))?;
                let link = name(link)?;
                (link != first).then_some(Change::AddVlan {
                    name: first,
                    link,
                    id,
                })
            }
            ("add-bridge", _) => {
                let members = members(rest)?;
                (!members.contains(&first)).then_some(Change::AddBridge {
                    name: first,
                    members,
                })
            }
            ("add-bond", [mode, others @ ..]) => {
                let members = members(others)?;
                let known = BOND_MODES.contains(&mode.as_str());
                (known && !members.contains(&first)).then_some(Change::AddBond {
                    name: first,
                    mode: mode.clone(),
                    members,
                })
            }
            ("delete", []) => Some(Change::Delete(first)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
