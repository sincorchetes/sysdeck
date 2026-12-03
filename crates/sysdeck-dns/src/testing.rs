//! What the tests of the panel share: a reading, a panel that has it, and the keys.

use std::net::IpAddr;

use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use crate::{
    bus::Command,
    job::Message,
    model::{Cache, Dnssec, Domain, Link, Server, Snapshot},
    panel::DnsPanel,
};

pub fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

pub fn snapshot() -> Snapshot {
    Snapshot {
        mode: "stub".into(),
        stub: "yes".into(),
        dnssec: "allow-downgrade".into(),
        over_tls: "no".into(),
        llmnr: "yes".into(),
        mdns: "resolve".into(),
        current: Some(Server {
            link: Link::Index(3),
            address: ip("192.168.1.1"),
        }),
        servers: vec![
            Server {
                link: Link::Global,
                address: ip("9.9.9.9"),
            },
            Server {
                link: Link::Index(3),
                address: ip("192.168.1.1"),
            },
            Server {
                link: Link::Index(3),
                address: ip("fe80::1"),
            },
        ],
        fallback: vec![ip("1.1.1.1")],
        domains: vec![
            Domain {
                link: Link::Index(3),
                name: "lan".into(),
                route_only: false,
            },
            Domain {
                link: Link::Index(3),
                name: "~.".into(),
                route_only: true,
            },
        ],
        cache: Cache {
            size: 120,
            hits: 900,
            misses: 100,
        },
        transactions: (2, 4321),
        dnssec_verdicts: Dnssec {
            secure: 10,
            insecure: 20,
            bogus: 0,
            indeterminate: 1,
        },
        names: vec![(1, "lo".into()), (3, "wlan0".into())],
    }
}

pub fn loaded() -> DnsPanel {
    let mut panel = DnsPanel::new();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    panel
}

pub fn press(panel: &mut DnsPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

pub fn type_text(panel: &mut DnsPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

pub fn sent(panel: &mut DnsPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}
