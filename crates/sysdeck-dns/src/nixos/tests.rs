use std::net::IpAddr;

use super::*;
use crate::model::{Domain, Server};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn snapshot() -> Snapshot {
    Snapshot {
        dnssec: "allow-downgrade".into(),
        over_tls: "opportunistic".into(),
        llmnr: "no".into(),
        mdns: "no".into(),
        fallback: vec![ip("9.9.9.9"), ip("2620:fe::9")],
        servers: vec![
            Server {
                link: Link::Global,
                address: ip("1.1.1.1"),
            },
            Server {
                link: Link::Index(2),
                address: ip("192.168.1.1"),
            },
        ],
        domains: vec![
            Domain {
                link: Link::Global,
                name: "example.org".into(),
                route_only: false,
            },
            Domain {
                link: Link::Global,
                name: ".".into(),
                route_only: true,
            },
            Domain {
                link: Link::Index(2),
                name: "lan".into(),
                route_only: false,
            },
        ],
        ..Snapshot::default()
    }
}

fn text(snapshot: &Snapshot) -> String {
    config(snapshot, true).unwrap()
}

#[test]
fn the_global_settings_of_the_resolver_are_options_of_nixos() {
    let text = text(&snapshot());
    for line in [
        "services.resolved.enable = true;",
        "services.resolved.dnssec = \"allow-downgrade\";",
        "services.resolved.dnsovertls = \"opportunistic\";",
        "services.resolved.llmnr = \"false\";",
        "services.resolved.fallbackDns = [ \"9.9.9.9\" \"2620:fe::9\" ];",
        "networking.nameservers = [ \"1.1.1.1\" ];",
        "services.resolved.domains = [ \"example.org\" \"~.\" ];",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}\n{text}");
    }
}

#[test]
fn what_belongs_to_an_interface_is_left_out() {
    let text = text(&snapshot());
    assert!(!text.contains("192.168.1.1") && !text.contains("lan"));
}

#[test]
fn yes_and_no_become_true_and_false_and_what_is_not_known_is_left_out() {
    let mut snap = snapshot();
    snap.dnssec = "yes".into();
    snap.over_tls = "no".into();
    snap.llmnr = "something new".into();
    let text = text(&snap);
    assert!(text.contains("dnssec = \"true\";") && text.contains("dnsovertls = \"false\";"));
    assert!(!text.contains("llmnr"));
}

#[test]
fn multicast_dns_is_said_not_to_be_written() {
    let mut snap = snapshot();
    snap.mdns = "yes".into();
    let text = text(&snap);
    assert!(text.contains("# Multicast DNS is on, but it is not written"));
    assert!(!text.contains("MulticastDNS"));
}

#[test]
fn a_machine_that_is_not_declarative_has_nothing_to_show() {
    assert_eq!(config(&snapshot(), false), None);
}

#[test]
fn a_domain_that_is_not_a_domain_is_never_written() {
    let mut snap = snapshot();
    snap.domains = vec![Domain {
        link: Link::Global,
        name: "x\"; evil = 1; \"".into(),
        route_only: false,
    }];
    let text = text(&snap);
    assert!(!text.contains("evil") && !text.contains("services.resolved.domains"));
}
