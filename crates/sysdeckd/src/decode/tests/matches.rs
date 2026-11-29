//! What the decoder extracts from a rule: interfaces, protocol and ports.

use super::*;

#[test]
fn output_interface_is_decoded() {
    let rule = base_rule()
        .with_expr(Meta::new(MetaType::OifName))
        .with_expr(Cmp::new(CmpOp::Eq, name_bytes("wlan0")));
    assert_eq!(decode_rule(&rule).oif.as_deref(), Some("wlan0"));
}

#[test]
fn a_negated_interface_match_is_kept_apart_from_the_interface() {
    let rule = match_iifname(base_rule(), CmpOp::Neq, "lo");
    let decoded = decode_rule(&rule);
    assert_eq!(decoded.not_iif.as_deref(), Some("lo"));
    assert_eq!(
        decoded.iif, None,
        "it must not become an interface of its own"
    );
}

fn network_byte(rule: NftRule, offset: u32, value: u8) -> NftRule {
    rule.with_expr(
        Payload::default()
            .with_dreg(Register::Reg1)
            .with_base(NFT_PAYLOAD_NETWORK_HEADER)
            .with_offset(offset)
            .with_len(1u32),
    )
    .with_expr(Cmp::new(CmpOp::Eq, vec![value]))
}

/// `iifname "hermesbr0" tcp dport 9090`, encoded the way iptables-nft does it:
/// the protocol comes from the IPv4 header, not from `meta l4proto`.
#[test]
fn decodes_the_protocol_iptables_nft_loads_from_the_ip_header() {
    let rule = match_iifname(base_rule(), CmpOp::Eq, "hermesbr0");
    let rule = network_byte(rule, 9, 6);
    let rule = rule
        .with_expr(
            Payload::default()
                .with_dreg(Register::Reg1)
                .with_base(NFT_PAYLOAD_TRANSPORT_HEADER)
                .with_offset(2u32)
                .with_len(2u32),
        )
        .with_expr(Cmp::new(CmpOp::Eq, 9090u16.to_be_bytes().to_vec()));
    let got = decode_rule(&rule);
    assert_eq!(got.iif.as_deref(), Some("hermesbr0"));
    assert_eq!(got.protocol.as_deref(), Some("tcp"));
    assert_eq!(got.dport, Some(9090));
}

#[test]
fn decodes_the_ipv6_next_header_byte() {
    let got = decode_rule(&network_byte(base_rule(), 6, 17));
    assert_eq!(got.protocol.as_deref(), Some("udp"));
}

#[test]
fn other_network_header_loads_are_not_a_protocol() {
    // Offset 12 is the IPv4 source address, and a two-byte load is not a protocol byte.
    assert_eq!(
        decode_rule(&network_byte(base_rule(), 12, 6)).protocol,
        None
    );
    let wide = base_rule()
        .with_expr(
            Payload::default()
                .with_dreg(Register::Reg1)
                .with_base(NFT_PAYLOAD_NETWORK_HEADER)
                .with_offset(9u32)
                .with_len(2u32),
        )
        .with_expr(Cmp::new(CmpOp::Eq, vec![6u8]));
    assert_eq!(decode_rule(&wide).protocol, None);
}

#[test]
fn a_negated_network_protocol_is_left_out() {
    let rule = base_rule()
        .with_expr(
            Payload::default()
                .with_dreg(Register::Reg1)
                .with_base(NFT_PAYLOAD_NETWORK_HEADER)
                .with_offset(9u32)
                .with_len(1u32),
        )
        .with_expr(Cmp::new(CmpOp::Neq, vec![6u8]));
    assert_eq!(decode_rule(&rule).protocol, None);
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
    let negated =
        NftRule::new(&Chain::new(&Table::new(ProtocolFamily::Ipv4).with_name("f")).with_name("c"))
            .unwrap()
            .with_expr(Meta::new(MetaType::L4Proto))
            .with_expr(Cmp::new(CmpOp::Neq, vec![6u8]));
    assert_eq!(decode_rule(&rule).protocol.as_deref(), Some("tcp"));
    assert_eq!(decode_rule(&negated).protocol, None);
}

#[test]
fn interface_name_stops_at_the_first_nul() {
    assert_eq!(interface_name(b"eth0\0\0\0\0"), "eth0");
    assert_eq!(interface_name(b"eth0"), "eth0");
}

#[test]
fn a_negated_outbound_interface_match_is_kept_apart_too() {
    let rule = base_rule()
        .with_expr(Meta::new(MetaType::OifName))
        .with_expr(Cmp::new(CmpOp::Neq, name_bytes("virbr0")));
    let decoded = decode_rule(&rule);
    assert_eq!(decoded.not_oif.as_deref(), Some("virbr0"));
    assert_eq!(decoded.oif, None);
}
