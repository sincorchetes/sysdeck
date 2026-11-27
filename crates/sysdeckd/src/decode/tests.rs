//! Shared helpers for the decoder tests; the tests themselves are split by topic.

use rustables::{
    Chain, ProtocolFamily, Table,
    expr::{Cmp, Counter, Immediate, Meta, Payload, Register, Reject, VerdictKind},
};

use super::*;

mod matches;
mod outcome;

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
