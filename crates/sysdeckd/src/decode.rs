//! Turns a decoded nftables rule into the sysdeck rule model.
//!
//! nftables rules are a flat list of expressions: a *load* (`meta iifname`,
//! `payload` of the transport header...) writes a register and the next `cmp`
//! compares it. We follow that pairing for the few things the panel shows and
//! ignore every expression we do not model (conntrack, bitwise masks, sets...).

use rustables::{
    Rule as NftRule,
    expr::{CmpOp, ExpressionVariant, MetaType, VerdictType},
    sys::NFT_PAYLOAD_TRANSPORT_HEADER,
};
use sysdeck_core::netfilter::{Rule, Verdict};

/// What the next `cmp` is comparing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pending {
    Nothing,
    InputInterface,
    OutputInterface,
    L4Protocol,
    DestinationPort,
}

const TRANSPORT_DPORT: (u32, u32) = (2, 2); // offset, length of the destination port

pub fn decode_rule(rule: &NftRule) -> Rule {
    let mut out = Rule {
        chain: rule.get_chain().cloned().unwrap_or_default(),
        iif: None,
        oif: None,
        protocol: None,
        dport: None,
        verdict: Verdict::Continue,
        packets: 0,
        bytes: 0,
    };
    let mut pending = Pending::Nothing;

    for expr in rule.get_expressions().into_iter().flat_map(|l| l.iter()) {
        let Some(variant) = expr.get_data() else {
            pending = Pending::Nothing;
            continue;
        };
        match variant {
            ExpressionVariant::Meta(meta) => {
                pending = match meta.get_key() {
                    Some(MetaType::IifName) => Pending::InputInterface,
                    Some(MetaType::OifName) => Pending::OutputInterface,
                    Some(MetaType::L4Proto) => Pending::L4Protocol,
                    _ => Pending::Nothing,
                };
            }
            ExpressionVariant::Payload(p) => {
                let is_dport = p.get_base() == Some(&NFT_PAYLOAD_TRANSPORT_HEADER)
                    && (p.get_offset().copied(), p.get_len().copied())
                        == (Some(TRANSPORT_DPORT.0), Some(TRANSPORT_DPORT.1));
                pending = if is_dport {
                    Pending::DestinationPort
                } else {
                    Pending::Nothing
                };
            }
            ExpressionVariant::Cmp(cmp) => {
                let bytes = cmp.get_data().and_then(|d| d.get_value());
                if let Some(bytes) = bytes {
                    let negated = cmp.get_op() == Some(&CmpOp::Neq);
                    apply_comparison(&mut out, pending, negated, bytes);
                }
                pending = Pending::Nothing;
            }
            ExpressionVariant::Counter(c) => {
                out.packets = c.nb_packets.unwrap_or(0);
                out.bytes = c.nb_bytes.unwrap_or(0);
            }
            ExpressionVariant::Immediate(imm) => {
                // Only the verdict register holds a verdict; plain data loads have none.
                if let Some(v) = imm.get_data().and_then(|d| d.get_verdict()) {
                    out.verdict = decode_verdict(v);
                }
                pending = Pending::Nothing;
            }
            ExpressionVariant::Reject(_) => {
                out.verdict = Verdict::Reject;
                pending = Pending::Nothing;
            }
            _ => pending = Pending::Nothing,
        }
    }
    out
}

fn apply_comparison(rule: &mut Rule, pending: Pending, negated: bool, bytes: &[u8]) {
    match pending {
        Pending::InputInterface => rule.iif = Some(interface_name(bytes, negated)),
        Pending::OutputInterface => rule.oif = Some(interface_name(bytes, negated)),
        // A negated protocol or port cannot be shown as a single value: leave it out.
        Pending::L4Protocol if !negated => {
            rule.protocol = bytes.first().map(|n| protocol_name(*n));
        }
        Pending::DestinationPort if !negated => {
            if let [hi, lo] = bytes {
                rule.dport = Some(u16::from_be_bytes([*hi, *lo]));
            }
        }
        _ => {}
    }
}

/// Interface names are NUL-padded; a negated match (`iifname != "x"`) shows as `!x`.
fn interface_name(bytes: &[u8], negated: bool) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let name = String::from_utf8_lossy(&bytes[..end]);
    if negated {
        format!("!{name}")
    } else {
        name.into_owned()
    }
}

fn protocol_name(number: u8) -> String {
    match number {
        1 => "icmp".to_owned(),
        6 => "tcp".to_owned(),
        17 => "udp".to_owned(),
        58 => "icmpv6".to_owned(),
        other => other.to_string(),
    }
}

fn decode_verdict(v: &rustables::expr::Verdict) -> Verdict {
    match v.get_code() {
        Some(VerdictType::Accept) => Verdict::Accept,
        Some(VerdictType::Drop) => Verdict::Drop,
        Some(VerdictType::Return) => Verdict::Return,
        Some(VerdictType::Queue) => Verdict::Queue,
        // `goto` does not come back to the calling chain, but both name a target.
        Some(VerdictType::Jump | VerdictType::Goto) => {
            Verdict::Jump(v.get_chain().cloned().unwrap_or_default())
        }
        Some(VerdictType::Continue | VerdictType::Break) | None => Verdict::Continue,
    }
}

#[cfg(test)]
mod tests {
    use rustables::{
        Chain, ProtocolFamily, Table,
        expr::{Cmp, Counter, Immediate, Meta, Payload, Register, Reject, VerdictKind},
    };

    use super::*;

    fn base_rule() -> NftRule {
        let table = Table::new(ProtocolFamily::Ipv4).with_name("filter");
        let chain = Chain::new(&table).with_name("nixos-fw");
        NftRule::new(&chain).unwrap()
    }

    fn name_bytes(name: &str) -> Vec<u8> {
        let mut bytes = name.as_bytes().to_vec();
        bytes.resize(16, 0); // the kernel pads interface names to IFNAMSIZ
        bytes
    }

    fn match_iifname(rule: NftRule, op: CmpOp, name: &str) -> NftRule {
        rule.with_expr(Meta::new(MetaType::IifName))
            .with_expr(Cmp::new(op, name_bytes(name)))
    }

    fn match_tcp_dport(rule: NftRule, port: u16) -> NftRule {
        rule.with_expr(Meta::new(MetaType::L4Proto))
            .with_expr(Cmp::new(CmpOp::Eq, vec![6u8]))
            .with_expr(
                Payload::default()
                    .with_dreg(Register::Reg1)
                    .with_base(NFT_PAYLOAD_TRANSPORT_HEADER)
                    .with_offset(2u32)
                    .with_len(2u32),
            )
            .with_expr(Cmp::new(CmpOp::Eq, port.to_be_bytes().to_vec()))
    }

    fn counter(rule: NftRule, packets: u64, bytes: u64) -> NftRule {
        rule.with_expr(
            Counter::default()
                .with_nb_packets(packets)
                .with_nb_bytes(bytes),
        )
    }

    fn jump(rule: NftRule, chain: &str) -> NftRule {
        rule.with_expr(Immediate::new_verdict(VerdictKind::Jump {
            chain: chain.into(),
        }))
    }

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
                chain: "nixos-fw".into(),
                iif: Some("tailscale0".into()),
                oif: None,
                protocol: Some("tcp".into()),
                dport: Some(22),
                verdict: Verdict::Jump("nixos-fw-accept".into()),
                packets: 5,
                bytes: 300,
            }
        );
    }

    #[test]
    fn output_interface_is_decoded() {
        let rule = base_rule()
            .with_expr(Meta::new(MetaType::OifName))
            .with_expr(Cmp::new(CmpOp::Eq, name_bytes("wlan0")));
        assert_eq!(decode_rule(&rule).oif.as_deref(), Some("wlan0"));
    }

    #[test]
    fn negated_interface_match_is_marked() {
        let rule = match_iifname(base_rule(), CmpOp::Neq, "lo");
        assert_eq!(decode_rule(&rule).iif.as_deref(), Some("!lo"));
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
    fn a_reject_expression_is_a_reject_verdict() {
        let rule = base_rule().with_expr(Reject::default());
        assert_eq!(decode_rule(&rule).verdict, Verdict::Reject);
    }

    #[test]
    fn a_negated_destination_port_is_left_out() {
        let rule = base_rule()
            .with_expr(
                Payload::default()
                    .with_dreg(Register::Reg1)
                    .with_base(NFT_PAYLOAD_TRANSPORT_HEADER)
                    .with_offset(2u32)
                    .with_len(2u32),
            )
            .with_expr(Cmp::new(CmpOp::Neq, 22u16.to_be_bytes().to_vec()));
        assert_eq!(decode_rule(&rule).dport, None);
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

    #[test]
    fn other_protocols_are_named_or_numbered() {
        for (number, want) in [(1u8, "icmp"), (17, "udp"), (58, "icmpv6"), (132, "132")] {
            let rule = base_rule()
                .with_expr(Meta::new(MetaType::L4Proto))
                .with_expr(Cmp::new(CmpOp::Eq, vec![number]));
            assert_eq!(decode_rule(&rule).protocol.as_deref(), Some(want));
        }
    }

    #[test]
    fn a_compare_is_not_paired_with_an_unmodeled_load() {
        // `meta mark 0x1` must not be mistaken for an interface name.
        let rule = base_rule()
            .with_expr(Meta::new(MetaType::Mark))
            .with_expr(Cmp::new(CmpOp::Eq, name_bytes("eth0")));
        assert_eq!(decode_rule(&rule).iif, None);
    }

    #[test]
    fn a_source_port_is_not_taken_for_the_destination_port() {
        let rule = base_rule()
            .with_expr(
                Payload::default()
                    .with_dreg(Register::Reg1)
                    .with_base(NFT_PAYLOAD_TRANSPORT_HEADER)
                    .with_offset(0u32)
                    .with_len(2u32),
            )
            .with_expr(Cmp::new(CmpOp::Eq, 22u16.to_be_bytes().to_vec()));
        assert_eq!(decode_rule(&rule).dport, None);
    }

    #[test]
    fn a_negated_port_is_left_out() {
        let rule = match_tcp_dport(base_rule(), 22);
        let negated = NftRule::new(
            &Chain::new(&Table::new(ProtocolFamily::Ipv4).with_name("f")).with_name("c"),
        )
        .unwrap()
        .with_expr(Meta::new(MetaType::L4Proto))
        .with_expr(Cmp::new(CmpOp::Neq, vec![6u8]));
        assert_eq!(decode_rule(&rule).protocol.as_deref(), Some("tcp"));
        assert_eq!(decode_rule(&negated).protocol, None);
    }

    #[test]
    fn interface_name_stops_at_the_first_nul() {
        assert_eq!(interface_name(b"eth0\0\0\0\0", false), "eth0");
        assert_eq!(interface_name(b"eth0", false), "eth0");
        assert_eq!(interface_name(b"eth0\0", true), "!eth0");
    }
}
