//! The firewall rules as the list the panel shows: interface headers with their
//! rules underneath. Pure data, no drawing.

use sysdeck_core::netfilter::{InterfaceRules, Rule, group_by_interface};

#[derive(Debug, Clone, PartialEq, Eq)]
// A rule is larger than a heading, but rows are short-lived and boxing would only add noise.
#[allow(clippy::large_enum_variant)]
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

/// A tab of the Firewall panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tab {
    /// The state of the firewall services (and the rules' loading notice).
    Status,
    /// Every rule, grouped by interface.
    All,
    /// The rules of one interface; `None` is "any interface".
    Interface(Option<String>),
}

/// The tabs for these rules, in order: Status always; once there are rules, All and one
/// tab per interface (named ones alphabetically, "any" last).
pub fn tabs(rules: &[Rule]) -> Vec<Tab> {
    let groups = group_by_interface(rules.to_vec());
    if groups.is_empty() {
        return vec![Tab::Status];
    }
    let mut out = vec![Tab::Status, Tab::All];
    out.extend(groups.into_iter().map(|g| Tab::Interface(g.interface)));
    out
}

/// What a tab lists. Status lists no rules; an interface tab lists only its rules, with
/// no heading since the tab already names the interface.
pub fn rows_of(rules: &[Rule], tab: &Tab) -> Vec<Row> {
    match tab {
        Tab::Status => vec![],
        Tab::All => rows(rules),
        Tab::Interface(name) => group_by_interface(rules.to_vec())
            .into_iter()
            .filter(|group| &group.interface == name)
            .flat_map(|group| group.rules.into_iter().map(Row::Rule))
            .collect(),
    }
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
            not_iif: None,
            not_oif: None,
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

    #[test]
    fn without_rules_there_is_only_the_status_tab() {
        assert_eq!(tabs(&[]), [Tab::Status]);
    }

    #[test]
    fn with_rules_there_are_status_all_and_one_tab_per_interface() {
        let got = tabs(&[
            rule(Some("tailscale0"), "a"),
            rule(None, "b"),
            rule(Some("lo"), "c"),
            rule(Some("tailscale0"), "d"),
        ]);
        assert_eq!(
            got,
            [
                Tab::Status,
                Tab::All,
                Tab::Interface(Some("lo".into())),
                Tab::Interface(Some("tailscale0".into())),
                Tab::Interface(None),
            ]
        );
    }

    #[test]
    fn the_status_tab_lists_no_rules() {
        assert!(rows_of(&[rule(Some("lo"), "a")], &Tab::Status).is_empty());
    }

    #[test]
    fn the_all_tab_lists_every_group() {
        let rules = [rule(Some("lo"), "a"), rule(None, "b")];
        assert_eq!(rows_of(&rules, &Tab::All), rows(&rules));
    }

    #[test]
    fn an_interface_tab_lists_only_its_rules_without_a_heading() {
        let rules = [
            rule(Some("tailscale0"), "a"),
            rule(Some("lo"), "b"),
            rule(Some("tailscale0"), "c"),
        ];
        assert_eq!(
            rows_of(&rules, &Tab::Interface(Some("tailscale0".into()))),
            [
                Row::Rule(rule(Some("tailscale0"), "a")),
                Row::Rule(rule(Some("tailscale0"), "c")),
            ]
        );
    }

    #[test]
    fn the_any_interface_tab_lists_the_rules_without_one() {
        let rules = [rule(Some("lo"), "a"), rule(None, "b")];
        assert_eq!(
            rows_of(&rules, &Tab::Interface(None)),
            [Row::Rule(rule(None, "b"))]
        );
    }

    #[test]
    fn a_tab_for_an_unknown_interface_is_empty() {
        let rules = [rule(Some("lo"), "a")];
        assert!(rows_of(&rules, &Tab::Interface(Some("eth9".into()))).is_empty());
    }
}
