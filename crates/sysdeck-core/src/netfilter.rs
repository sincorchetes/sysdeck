//! Firewall rule model and its grouping by network interface.
//!
//! Pure data: it knows nothing about how rules are read (netlink, firewalld...).

use std::collections::BTreeMap;

/// What a rule does with a matching packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Accept,
    Drop,
    Reject,
    Return,
    /// Hand the packet to a userspace queue.
    Queue,
    /// No terminal action: the rule only counts or logs, evaluation goes on.
    Continue,
    /// Continue in another chain (`jump`/`goto`).
    Jump(String),
}

/// One active firewall rule, reduced to what the panel shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// nftables family name: `ip`, `ip6`, `inet`, `arp`, `bridge` or `netdev`.
    /// IPv4 and IPv6 tables share table and chain names, so it tells them apart.
    pub family: String,
    /// nftables table name (`filter`, `nat`...).
    pub table: String,
    pub chain: String,
    /// Inbound interface the rule matches (`iifname`).
    pub iif: Option<String>,
    /// Outbound interface the rule matches (`oifname`).
    pub oif: Option<String>,
    /// Inbound interface the rule must *not* come from (`iifname != "x"`).
    pub not_iif: Option<String>,
    /// Outbound interface the rule must *not* go to (`oifname != "x"`).
    pub not_oif: Option<String>,
    pub protocol: Option<String>,
    pub dport: Option<u16>,
    pub verdict: Verdict,
    pub packets: u64,
    pub bytes: u64,
}

impl Rule {
    /// The interface this rule is listed under: inbound first, then outbound.
    pub fn interface(&self) -> Option<&str> {
        self.iif.as_deref().or(self.oif.as_deref())
    }
}

/// The rules that apply to one interface; `interface == None` holds the rules
/// that match any interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceRules {
    pub interface: Option<String>,
    pub rules: Vec<Rule>,
}

/// Groups rules by interface. Named interfaces come first in alphabetical
/// order, the interface-less group last. Rule order inside a group is kept.
pub fn group_by_interface(rules: Vec<Rule>) -> Vec<InterfaceRules> {
    let mut named: BTreeMap<String, Vec<Rule>> = BTreeMap::new();
    let mut any = Vec::new();
    for rule in rules {
        match rule.interface().map(str::to_owned) {
            Some(name) => named.entry(name).or_default().push(rule),
            None => any.push(rule),
        }
    }
    let mut groups: Vec<_> = named
        .into_iter()
        .map(|(name, rules)| InterfaceRules {
            interface: Some(name),
            rules,
        })
        .collect();
    if !any.is_empty() {
        groups.push(InterfaceRules {
            interface: None,
            rules: any,
        });
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(chain: &str, iif: Option<&str>, dport: Option<u16>, verdict: Verdict) -> Rule {
        Rule {
            family: "ip".into(),
            table: "filter".into(),
            chain: chain.into(),
            iif: iif.map(Into::into),
            oif: None,
            not_iif: None,
            not_oif: None,
            protocol: dport.map(|_| "tcp".into()),
            dport,
            verdict,
            packets: 0,
            bytes: 0,
        }
    }

    fn jump_accept() -> Verdict {
        Verdict::Jump("nixos-fw-accept".into())
    }

    /// The `nixos-fw` chain of a real NixOS machine (iptables-nft).
    fn nixos_fw() -> Vec<Rule> {
        vec![
            rule("nixos-fw", Some("lo"), None, jump_accept()),
            rule("nixos-fw", None, None, jump_accept()), // ct state related,established
            rule("nixos-fw", Some("hermesbr0"), Some(9090), jump_accept()),
            rule("nixos-fw", Some("tailscale0"), Some(22), jump_accept()),
            rule("nixos-fw", Some("tailscale0"), Some(2222), jump_accept()),
        ]
    }

    #[test]
    fn interface_prefers_inbound_then_outbound() {
        let mut r = rule("c", Some("eth0"), None, Verdict::Accept);
        r.oif = Some("wlan0".into());
        assert_eq!(r.interface(), Some("eth0"));
        r.iif = None;
        assert_eq!(r.interface(), Some("wlan0"));
        r.oif = None;
        assert_eq!(r.interface(), None);
    }

    #[test]
    fn groups_named_interfaces_alphabetically_and_any_last() {
        let groups = group_by_interface(nixos_fw());
        let names: Vec<_> = groups.iter().map(|g| g.interface.as_deref()).collect();
        assert_eq!(
            names,
            [Some("hermesbr0"), Some("lo"), Some("tailscale0"), None]
        );
    }

    #[test]
    fn keeps_rule_order_inside_a_group() {
        let groups = group_by_interface(nixos_fw());
        let tailscale = groups
            .iter()
            .find(|g| g.interface.as_deref() == Some("tailscale0"))
            .unwrap();
        let ports: Vec<_> = tailscale.rules.iter().map(|r| r.dport).collect();
        assert_eq!(ports, [Some(22), Some(2222)]);
    }

    #[test]
    fn rules_without_interface_go_to_the_any_group() {
        let groups = group_by_interface(nixos_fw());
        let any = groups.last().unwrap();
        assert_eq!(any.interface, None);
        assert_eq!(any.rules.len(), 1);
    }

    #[test]
    fn no_any_group_when_every_rule_has_an_interface() {
        let rules = vec![rule("c", Some("eth0"), Some(80), Verdict::Accept)];
        let groups = group_by_interface(rules);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].interface.as_deref(), Some("eth0"));
    }

    #[test]
    fn no_rules_means_no_groups() {
        assert!(group_by_interface(vec![]).is_empty());
    }

    #[test]
    fn outbound_only_rules_are_listed_under_their_outbound_interface() {
        let mut r = rule("c", None, None, Verdict::Drop);
        r.oif = Some("wlan0".into());
        let groups = group_by_interface(vec![r]);
        assert_eq!(groups[0].interface.as_deref(), Some("wlan0"));
    }
}
