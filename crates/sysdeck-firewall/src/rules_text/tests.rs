use super::*;

fn rule(iif: Option<&str>, oif: Option<&str>) -> Rule {
    Rule {
        family: "ip6".into(),
        table: "filter".into(),
        chain: "nixos-fw".into(),
        iif: iif.map(Into::into),
        oif: oif.map(Into::into),
        not_iif: None,
        not_oif: None,
        protocol: Some("tcp".into()),
        dport: Some(22),
        verdict: Verdict::Jump("nixos-fw-accept".into()),
        packets: 3,
        bytes: 180,
    }
}

fn text(lines: &[Line<'static>]) -> Vec<String> {
    lines.iter().map(|l| l.to_string()).collect()
}

#[test]
fn bytes_are_shown_in_binary_units() {
    for (bytes, want) in [
        (0, "0 B"),
        (1023, "1023 B"),
        (1024, "1.0 KiB"),
        (1536, "1.5 KiB"),
        (5 * 1024 * 1024, "5.0 MiB"),
        (18_144_551_866, "16.9 GiB"),
        (3 * 1024_u64.pow(4), "3.0 TiB"),
        (u64::MAX, "16777216.0 TiB"),
    ] {
        assert_eq!(human_bytes(bytes), want, "{bytes}");
    }
}

#[test]
fn a_rule_reads_like_an_nft_line() {
    assert_eq!(
        rule_text(&rule(Some("tailscale0"), None)),
        "  ip6 filter/nixos-fw  tcp:22  → jump nixos-fw-accept  3 pkts, 180 B"
    );
}

#[test]
fn the_outbound_interface_is_shown_when_the_heading_is_the_inbound_one() {
    let both = rule_text(&rule(Some("hermesbr0"), Some("virbr0")));
    assert!(both.contains("out virbr0"), "{both}");
    let only_out = rule_text(&rule(None, Some("virbr0")));
    assert!(!only_out.contains("out virbr0"), "{only_out}");
    let only_in = rule_text(&rule(Some("hermesbr0"), None));
    assert!(!only_in.contains("out "), "{only_in}");
}

#[test]
fn the_match_shows_protocol_and_port_when_known() {
    let mut r = rule(None, None);
    assert_eq!(matches_text(&r), "tcp:22");
    r.dport = None;
    assert_eq!(matches_text(&r), "tcp");
    r.protocol = None;
    assert_eq!(matches_text(&r), "");
    r.dport = Some(53);
    assert_eq!(matches_text(&r), ":53");
}

#[test]
fn a_rule_without_matches_has_no_blank_column() {
    let mut r = rule(None, None);
    r.protocol = None;
    r.dport = None;
    r.verdict = Verdict::Accept;
    assert_eq!(
        rule_text(&r),
        "  ip6 filter/nixos-fw  → accept  3 pkts, 180 B"
    );
}

#[test]
fn every_verdict_has_a_label() {
    for (verdict, want) in [
        (Verdict::Accept, "accept"),
        (Verdict::Drop, "drop"),
        (Verdict::Reject, "reject"),
        (Verdict::Return, "return"),
        (Verdict::Queue, "queue"),
        (Verdict::Continue, "continue"),
        (Verdict::Jump("x".into()), "jump x"),
    ] {
        assert_eq!(verdict_text(&verdict), want);
    }
}

#[test]
fn nothing_is_said_before_the_rules_are_asked_for() {
    assert!(notice(&Load::Idle).is_empty());
}

#[test]
fn loading_and_empty_say_so() {
    assert_eq!(text(&notice(&Load::Loading)), ["Loading rules…"]);
    assert_eq!(text(&notice(&Load::Ready(vec![]))), ["No rules."]);
}

#[test]
fn nothing_is_said_once_there_are_rules_to_list() {
    assert!(notice(&Load::Ready(vec![rule(Some("lo"), None)])).is_empty());
}

#[test]
fn every_failure_has_its_own_message() {
    let denied = text(&notice(&Load::Failed(RulesFailure::Denied)));
    assert!(denied[0].contains("wheel"), "{denied:?}");
    let missing = text(&notice(&Load::Failed(RulesFailure::Unavailable)));
    assert!(missing[0].contains("sysdeckd"), "{missing:?}");
    let other = text(&notice(&Load::Failed(RulesFailure::Other("boom".into()))));
    assert_eq!(other, ["Could not read the rules: boom"]);
}

fn two_groups() -> Vec<Rule> {
    vec![rule(Some("tailscale0"), None), rule(None, None)]
}

#[test]
fn the_all_tab_lists_the_rules_under_their_interface() {
    let got = text(&list(&two_groups(), &Tab::All));
    assert_eq!(got[0], "tailscale0");
    assert!(got[1].starts_with("  ip6 filter/nixos-fw"), "{got:?}");
    assert_eq!(got[2], "any interface");
    assert_eq!(got.len(), 4);
}

#[test]
fn an_interface_tab_lists_only_its_rules_without_a_heading() {
    let got = text(&list(
        &two_groups(),
        &Tab::Interface(Some("tailscale0".into())),
    ));
    assert_eq!(got.len(), 1);
    assert!(got[0].starts_with("  ip6 filter/nixos-fw"), "{got:?}");
}

#[test]
fn the_status_tab_lists_no_rules() {
    assert!(list(&two_groups(), &Tab::Status).is_empty());
}

#[test]
fn tabs_are_labelled_by_what_they_show() {
    assert_eq!(tab_label(&Tab::Status), "Status");
    assert_eq!(tab_label(&Tab::All), "All");
    assert_eq!(tab_label(&Tab::Interface(Some("lo".into()))), "lo");
    assert_eq!(tab_label(&Tab::Interface(None)), "any interface");
}

#[test]
fn negated_interfaces_are_spelled_out_in_the_rule() {
    let mut r = rule(None, None);
    r.not_iif = Some("tailscale0".into());
    assert!(
        rule_text(&r).contains("  not in tailscale0  → "),
        "{}",
        rule_text(&r)
    );
    r.not_iif = None;
    r.not_oif = Some("virbr0".into());
    assert!(
        rule_text(&r).contains("  not out virbr0  → "),
        "{}",
        rule_text(&r)
    );
    assert!(!rule_text(&rule(None, None)).contains("not "));
}
