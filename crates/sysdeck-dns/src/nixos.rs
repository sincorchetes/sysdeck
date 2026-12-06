//! What the panel shows, as the lines of a NixOS configuration: `services.resolved` with the
//! global settings of `systemd-resolved`, the servers and domains that are global, and the
//! fallback servers. sysdeck writes none of it; the user reads it and copies it where their
//! configuration is.
//!
//! What belongs to an interface is left out: it comes from the network manager (NetworkManager
//! pushes it to the resolver), which is where it is kept. Multicast DNS is not written either: it
//! has an option of its own only in the newest releases and goes through `extraConfig` before.

use sysdeck_core::nix::{Config, Value};

use crate::model::{Link, Snapshot};

/// The configuration for what was read, or `None` on a machine that is not declarative.
pub fn config(snapshot: &Snapshot, declarative: bool) -> Option<String> {
    if !declarative {
        return None;
    }
    let mut config = Config::default();
    config.comment("What systemd-resolved has now, from the DNS panel.");
    config.set("services.resolved.enable", Value::Bool(true));
    for (option, value, words) in [
        (
            "dnssec",
            &snapshot.dnssec,
            &[("allow-downgrade", "allow-downgrade")][..],
        ),
        (
            "dnsovertls",
            &snapshot.over_tls,
            &[("opportunistic", "opportunistic")][..],
        ),
        ("llmnr", &snapshot.llmnr, &[("resolve", "resolve")][..]),
    ] {
        if let Some(word) = setting(value, words) {
            config.set(&format!("services.resolved.{option}"), Value::Text(word));
        }
    }
    if !snapshot.mdns.is_empty() && snapshot.mdns != "no" {
        config.comment(
            "Multicast DNS is on, but it is not written: its option depends on the release.",
        );
    }
    let fallback: Vec<Value> = snapshot
        .fallback
        .iter()
        .map(|a| Value::Text(a.to_string()))
        .collect();
    if !fallback.is_empty() {
        config.set("services.resolved.fallbackDns", Value::List(fallback));
    }
    let servers: Vec<Value> = snapshot
        .servers
        .iter()
        .filter(|s| s.link == Link::Global)
        .map(|s| Value::Text(s.address.to_string()))
        .collect();
    if !servers.is_empty() {
        config.set("networking.nameservers", Value::List(servers));
    }
    let domains: Vec<Value> = snapshot
        .domains
        .iter()
        .filter(|d| d.link == Link::Global && is_domain(&d.name))
        .map(|d| Value::Text(format!("{}{}", if d.route_only { "~" } else { "" }, d.name)))
        .collect();
    if !domains.is_empty() {
        config.set("services.resolved.domains", Value::List(domains));
    }
    Some(config.render())
}

/// The value `services.resolved` takes for what the resolver says: `yes` and `no` are `true`
/// and `false`, and the words of `words` stand for themselves. Anything else is left out.
fn setting(value: &str, words: &[(&str, &str)]) -> Option<String> {
    match value {
        "yes" => Some("true".to_owned()),
        "no" => Some("false".to_owned()),
        other => words
            .iter()
            .find(|(said, _)| *said == other)
            .map(|(_, written)| (*written).to_owned()),
    }
}

/// A domain as resolvers take them: dot-separated names of letters, digits, `-` and `_`, or the
/// root, which is `.`.
fn is_domain(name: &str) -> bool {
    name == "."
        || (!name.is_empty()
            && name.len() <= 253
            && name.split('.').all(|label| {
                !label.is_empty()
                    && label
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            }))
}

#[cfg(test)]
mod tests;
