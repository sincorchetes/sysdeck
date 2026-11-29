//! What the decoder reports about a rule as a whole: verdict, counters, family and table.

use super::*;

/// `iifname "tailscale0" tcp dport 22 counter packets 5 bytes 300 jump nixos-fw-accept`
#[test]
fn decodes_a_real_nixos_firewall_rule() {
    let rule = jump(
        counter(
            match_tcp_dport(match_iifname(base_rule(), CmpOp::Eq, "tailscale0"), 22),
            5,
            300,
        ),
        "nixos-fw-accept",
    );
    assert_eq!(
        decode_rule(&rule),
        Rule {
            family: "ip".into(),
            table: "filter".into(),
            chain: "nixos-fw".into(),
            iif: Some("tailscale0".into()),
            oif: None,
            not_iif: None,
            not_oif: None,
            protocol: Some("tcp".into()),
            dport: Some(22),
            verdict: Verdict::Jump("nixos-fw-accept".into()),
            packets: 5,
            bytes: 300,
        }
    );
}

#[test]
fn a_rule_without_matches_only_has_its_verdict() {
    let rule = counter(
        base_rule().with_expr(Immediate::new_verdict(VerdictKind::Accept)),
        29397,
        9332365,
    );
    let got = decode_rule(&rule);
    assert_eq!((got.iif, got.protocol, got.dport), (None, None, None));
    assert_eq!(
        (got.verdict, got.packets, got.bytes),
        (Verdict::Accept, 29397, 9332365)
    );
}

#[test]
fn every_verdict_kind_is_mapped() {
    let cases = [
        (VerdictKind::Accept, Verdict::Accept),
        (VerdictKind::Drop, Verdict::Drop),
        (VerdictKind::Return, Verdict::Return),
        (VerdictKind::Queue, Verdict::Queue),
        (VerdictKind::Continue, Verdict::Continue),
        (VerdictKind::Break, Verdict::Continue),
        (
            VerdictKind::Jump { chain: "a".into() },
            Verdict::Jump("a".into()),
        ),
        (
            VerdictKind::Goto { chain: "b".into() },
            Verdict::Jump("b".into()),
        ),
    ];
    for (kind, want) in cases {
        let got = decode_rule(&base_rule().with_expr(Immediate::new_verdict(kind.clone())));
        assert_eq!(got.verdict, want, "{kind:?}");
    }
}

#[test]
fn the_rule_carries_its_family_and_table() {
    for (family, name) in [
        (ProtocolFamily::Ipv4, "ip"),
        (ProtocolFamily::Ipv6, "ip6"),
        (ProtocolFamily::Inet, "inet"),
        (ProtocolFamily::Arp, "arp"),
        (ProtocolFamily::NetDev, "netdev"),
        (ProtocolFamily::Bridge, "bridge"),
    ] {
        let table = Table::new(family).with_name("filter");
        let rule = NftRule::new(&Chain::new(&table).with_name("c")).unwrap();
        let got = decode_rule(&rule);
        assert_eq!(got.family, name, "{family:?}");
        assert_eq!(got.table, "filter");
    }
}

#[test]
fn a_reject_expression_is_a_reject_verdict() {
    let rule = base_rule().with_expr(Reject::default());
    assert_eq!(decode_rule(&rule).verdict, Verdict::Reject);
}

#[test]
fn a_plain_data_load_does_not_set_a_verdict() {
    let rule = base_rule().with_expr(Immediate::new_data(vec![1], Register::Reg1));
    assert_eq!(decode_rule(&rule).verdict, Verdict::Continue);
}

#[test]
fn a_rule_with_no_verdict_continues() {
    assert_eq!(
        decode_rule(&counter(base_rule(), 1, 2)).verdict,
        Verdict::Continue
    );
}
