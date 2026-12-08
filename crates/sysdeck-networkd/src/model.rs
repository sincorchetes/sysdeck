//! What `networkd` says about its interfaces, read from the JSON of `Describe`. It is
//! untrusted: sizes and counts are bounded and what is not understood is left out.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde_json::Value;

const MAX_JSON: usize = 2 * 1024 * 1024;
const MAX_LINKS: usize = 128;
const MAX_ITEMS: usize = 16;
const MAX_TEXT: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Link {
    pub index: i32,
    pub name: String,
    pub kind: String,
    /// What the interface is doing, and what `networkd` has done with it.
    pub operational: String,
    pub administrative: String,
    /// Addresses with their prefix.
    pub addresses: Vec<String>,
    pub gateways: Vec<String>,
    pub dns: Vec<String>,
    /// The `.network` file that configures it.
    pub file: Option<String>,
}

impl Link {
    /// Whether that file was written by netplan, which then is where it is changed.
    pub fn written_by_netplan(&self) -> bool {
        self.file
            .as_deref()
            .is_some_and(|f| f.contains("-netplan-"))
    }
}

fn text(value: &Value) -> Option<String> {
    let text: String = value
        .as_str()?
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect();
    Some(text).filter(|t| !t.is_empty())
}

/// An address, which `networkd` gives as its bytes.
fn address(value: &Value) -> Option<IpAddr> {
    let bytes: Vec<u8> = value
        .as_array()?
        .iter()
        .take(17)
        .map(|b| b.as_u64().and_then(|b| u8::try_from(b).ok()))
        .collect::<Option<_>>()?;
    if let Ok(four) = <[u8; 4]>::try_from(bytes.as_slice()) {
        return Some(IpAddr::V4(Ipv4Addr::from(four)));
    }
    let sixteen = <[u8; 16]>::try_from(bytes.as_slice()).ok()?;
    Some(IpAddr::V6(Ipv6Addr::from(sixteen)))
}

fn items<'a>(link: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    link.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// At most [`MAX_ITEMS`] different ones.
fn distinct(found: impl Iterator<Item = String>) -> Vec<String> {
    let mut kept = Vec::new();
    for item in found.take(256) {
        if !kept.contains(&item) && kept.len() < MAX_ITEMS {
            kept.push(item);
        }
    }
    kept
}

fn link(value: &Value) -> Option<Link> {
    let field = |key: &str| value.get(key).and_then(text).unwrap_or_default();
    let addresses = items(value, "Addresses").filter_map(|a| {
        let found = address(a.get("Address")?)?;
        let prefix = a.get("PrefixLength")?.as_u64().filter(|p| *p <= 128)?;
        Some(format!("{found}/{prefix}"))
    });
    let gateways = items(value, "Routes")
        .filter(|r| r.get("DestinationPrefixLength").and_then(Value::as_u64) == Some(0))
        .filter_map(|r| address(r.get("Gateway")?).map(|g| g.to_string()));
    let dns = items(value, "DNS").filter_map(|d| address(d.get("Address")?).map(|a| a.to_string()));
    Some(Link {
        index: i32::try_from(value.get("Index")?.as_i64()?).ok()?,
        name: value.get("Name").and_then(text)?,
        kind: field("Type"),
        operational: field("OperationalState"),
        administrative: field("AdministrativeState"),
        addresses: distinct(addresses),
        gateways: distinct(gateways),
        dns: distinct(dns),
        file: value.get("NetworkFile").and_then(text),
    })
}

/// The interfaces in what `Describe` returned, the loopback left out.
pub fn links(json: &str) -> Option<Vec<Link>> {
    if json.len() > MAX_JSON {
        return None;
    }
    let value: Value = serde_json::from_str(json).ok()?;
    let found = value.get("Interfaces")?.as_array()?;
    Some(
        found
            .iter()
            .take(MAX_LINKS)
            .filter_map(link)
            .filter(|l| l.kind != "loopback")
            .collect(),
    )
}

#[cfg(test)]
pub mod tests;
