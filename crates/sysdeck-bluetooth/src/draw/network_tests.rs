//! What the panel shows about sharing the connection and the network of a device.

use super::tests::{adapter, device, find, panel_with, render, screen};
use super::*;
use crate::model::Snapshot;

#[test]
fn the_header_says_when_the_connection_is_shared() {
    let mut off = panel_with(true, false, vec![]);
    assert!(!screen(&mut off, 100, 8).contains("Sharing the connection"));
    let mut on = panel_with(true, false, vec![]);
    on.status = Load::Ready(Snapshot {
        adapter: Some(Adapter {
            sharing: true,
            discoverable: false,
            ..adapter(true, false)
        }),
        devices: vec![],
    });
    let buffer = render(&mut on, 100, 8);
    let (x, y) = find(&buffer, "Sharing the connection");
    assert_eq!(buffer[(x, y)].fg, palette::good());
}

#[test]
fn each_device_shows_whether_it_offers_its_network_and_whether_it_is_in_use() {
    let with = |network| Device {
        network,
        ..device("Phone", true, false)
    };
    for (network, word) in [
        (None, "-"),
        (Some(false), "Offered"),
        (Some(true), "In use"),
    ] {
        let mut panel = panel_with(true, false, vec![with(network)]);
        let text = screen(&mut panel, 120, 8);
        let row = text.lines().find(|l| l.contains("Phone")).unwrap();
        assert!(row.contains(word), "{word}: {row}");
    }
}

#[test]
fn the_question_of_sharing_is_asked_in_yellow_below_the_list() {
    let mut panel = panel_with(true, false, vec![device("A", true, false)]);
    panel.sharing_question = true;
    let buffer = render(&mut panel, 160, 8);
    let (x, y) = find(&buffer, "Share this machine's connection");
    assert_eq!((y, buffer[(x, y)].fg), (7, palette::warn()));
}
