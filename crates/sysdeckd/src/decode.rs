//! Turns a decoded nftables rule into the sysdeck rule model.
//!
//! nftables rules are a flat list of expressions: a *load* (`meta iifname`,
//! `payload` of the transport header...) writes a register and the next `cmp`
//! compares it. We follow that pairing for the few things the panel shows and
//! ignore every expression we do not model (conntrack, bitwise masks, sets...).

use rustables::{
    Rule as NftRule,
    expr::{CmpOp, ExpressionVariant, MetaType, VerdictType},
    sys::{NFT_PAYLOAD_NETWORK_HEADER, NFT_PAYLOAD_TRANSPORT_HEADER},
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
const IPV4_PROTOCOL: u32 = 9; // offset of the one-byte `protocol` field in the IPv4 header
const IPV6_NEXT_HEADER: u32 = 6; // offset of the one-byte `next header` field in the IPv6 header

pub fn decode_rule(rule: &NftRule) -> Rule {
    let mut out = Rule {
        family: family_name(rule),
        table: rule.get_table().cloned().unwrap_or_default(),
        chain: rule.get_chain().cloned().unwrap_or_default(),
        iif: None,
        oif: None,
        not_iif: None,
        not_oif: None,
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
            ExpressionVariant::Payload(p) => pending = payload_load(p),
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

/// The nftables family name (`ip`, `ip6`...) of a rule.
///
/// rustables keeps a rule's family private and offers no getter, but it is part of
/// the `Debug` output (`Rule { family: Ipv4, ... }`). The tests below fail if that
/// format ever changes, instead of silently losing the family.
fn family_name(rule: &NftRule) -> String {
    let debug = format!("{rule:?}");
    let family = debug
        .strip_prefix("Rule { family: ")
        .and_then(|rest| rest.split([',', ' ']).next())
        .unwrap_or_default();
    match family {
        "Ipv4" => "ip".to_owned(),
        "Ipv6" => "ip6".to_owned(),
        "Inet" => "inet".to_owned(),
        "Arp" => "arp".to_owned(),
        "NetDev" => "netdev".to_owned(),
        "Bridge" => "bridge".to_owned(),
        other => other.to_lowercase(),
    }
}

/// What a `payload` load reads, for the few header fields the panel shows.
///
/// iptables-nft does not emit `meta l4proto`: it loads the protocol byte straight
/// from the network header (IPv4 `protocol` at offset 9, IPv6 `next header` at 6).
fn payload_load(p: &rustables::expr::Payload) -> Pending {
    let place = (
        p.get_base().copied(),
        p.get_offset().copied(),
        p.get_len().copied(),
    );
    match place {
        (Some(NFT_PAYLOAD_TRANSPORT_HEADER), Some(o), Some(l)) if (o, l) == TRANSPORT_DPORT => {
            Pending::DestinationPort
        }
        (Some(NFT_PAYLOAD_NETWORK_HEADER), Some(o), Some(1))
            if o == IPV4_PROTOCOL || o == IPV6_NEXT_HEADER =>
        {
            Pending::L4Protocol
        }
        _ => Pending::Nothing,
    }
}

fn apply_comparison(rule: &mut Rule, pending: Pending, negated: bool, bytes: &[u8]) {
    match pending {
        Pending::InputInterface if negated => rule.not_iif = Some(interface_name(bytes)),
        Pending::InputInterface => rule.iif = Some(interface_name(bytes)),
        Pending::OutputInterface if negated => rule.not_oif = Some(interface_name(bytes)),
        Pending::OutputInterface => rule.oif = Some(interface_name(bytes)),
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

/// Interface names are NUL-padded.
fn interface_name(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(bytes.get(..end).unwrap_or(bytes)).into_owned()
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
mod tests;
