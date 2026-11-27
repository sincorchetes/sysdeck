//! The firewall rules as the list the panel shows: interface headers with their
//! rules underneath. Pure data, no drawing.

use sysdeck_core::netfilter::{InterfaceRules, Rule, group_by_interface};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// An interface heading; `None` stands for the rules that match any interface.
    Header(Option<String>),
    Rule(Rule),
}

/// Rows grouped by interface: named interfaces alphabetically, "any" last.
pub fn rows(rules: &[Rule]) -> Vec<Row> {
    group_by_interface(rules.to_vec())
        .into_iter()
        .flat_map(|InterfaceRules { interface, rules }| {
            std::iter::once(Row::Header(interface)).chain(rules.into_iter().map(Row::Rule))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use sysdeck_core::netfilter::Verdict;

    use super::*;

    fn rule(iif: Option<&str>, chain: &str) -> Rule {
        Rule {
            family: "ip".into(),
            table: "filter".into(),
            chain: chain.into(),
            iif: iif.map(Into::into),
            oif: None,
            protocol: None,
            dport: None,
            verdict: Verdict::Accept,
            packets: 0,
            bytes: 0,
        }
    }

    #[test]
    fn each_interface_gets_a_header_followed_by_its_rules() {
        let got = rows(&[
            rule(Some("tailscale0"), "a"),
            rule(None, "b"),
            rule(Some("lo"), "c"),
            rule(Some("tailscale0"), "d"),
        ]);
        assert_eq!(
            got,
            [
                Row::Header(Some("lo".into())),
                Row::Rule(rule(Some("lo"), "c")),
                Row::Header(Some("tailscale0".into())),
                Row::Rule(rule(Some("tailscale0"), "a")),
                Row::Rule(rule(Some("tailscale0"), "d")),
                Row::Header(None),
                Row::Rule(rule(None, "b")),
            ]
        );
    }

    #[test]
    fn no_rules_means_no_rows() {
        assert!(rows(&[]).is_empty());
    }
}
