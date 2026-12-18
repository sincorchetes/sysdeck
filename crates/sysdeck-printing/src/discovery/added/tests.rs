use sysdeck_ipp::{SafeText, Uri};

use super::*;
use crate::{
    discovery::samples::{found, network, usb},
    fixtures::printer,
};

fn queue(uri: &str) -> Printer {
    let mut made = printer("q");
    made.device_uri = Some(Uri::new(uri).unwrap());
    made
}

/// How many of the network printers are still listed with a queue at `uri`.
fn network_listed(found: NetworkPrinter, uri: &str) -> usize {
    let all = Found {
        usb: vec![],
        network: Some(vec![found]),
    };
    all.entries(&[queue(uri)]).len()
}

/// The same for a USB printer.
fn usb_listed(found: UsbPrinter, uri: &str) -> usize {
    let all = Found {
        usb: vec![found],
        network: None,
    };
    all.entries(&[queue(uri)]).len()
}

#[test]
fn nothing_added_means_everything_is_listed_usb_first() {
    let all = found();
    let entries = all.entries(&[]);
    assert_eq!(entries.len(), 2);
    assert!(matches!(entries[0], Entry::Usb(_)));
    assert!(matches!(entries[1], Entry::Network(_)));
    assert!(Found::default().entries(&[]).is_empty());
}

#[test]
fn a_queue_without_a_device_uri_hides_nothing() {
    assert_eq!(found().entries(&[printer("q")]).len(), 2);
}

#[test]
fn a_usb_queue_hides_the_printer_with_the_same_make_and_model() {
    assert_eq!(
        usb_listed(usb(), "usb://HP/LaserJet%201020?serial=ABC123"),
        0
    );
    assert_eq!(usb_listed(usb(), "usb://HP/DeskJet?serial=ABC123"), 1);
    assert_eq!(usb_listed(usb(), "usb://Canon/LaserJet%201020"), 1);
    assert_eq!(usb_listed(usb(), "ipp://hp/LaserJet%201020"), 1);
}

#[test]
fn the_serial_tells_two_printers_of_one_model_apart() {
    assert_eq!(
        usb_listed(usb(), "usb://HP/LaserJet%201020?serial=OTHER"),
        1
    );
    assert_eq!(
        usb_listed(usb(), "usb://hp/laserjet%201020?serial=abc123&x=1"),
        0,
        "case does not matter, nor what follows"
    );
    assert_eq!(usb_listed(usb(), "usb://HP/LaserJet%201020"), 0);
    let mut without = usb();
    without.serial = None;
    assert_eq!(
        usb_listed(without, "usb://HP/LaserJet%201020?serial=ABC123"),
        0,
        "no serial on the device: make and model are all there is"
    );
}

#[test]
fn a_usb_printer_that_does_not_say_its_make_or_model_is_never_hidden() {
    let mut nameless = usb();
    nameless.manufacturer = None;
    nameless.product = None;
    nameless.device_id = None;
    assert_eq!(usb_listed(nameless, "usb://HP/LaserJet"), 1);
}

#[test]
fn a_queue_at_the_host_or_the_address_hides_the_network_printer() {
    for uri in [
        "ipp://office.local:631/ipp/print",
        "ipps://OFFICE.local/ipp/print",
        "http://office.local./printers/x",
        "ipp://192.168.1.20/ipp/print",
        "socket://192.168.1.20:9100",
        "ipp://user:secret@office.local/ipp/print",
    ] {
        assert_eq!(network_listed(network(), uri), 0, "{uri}");
    }
    for uri in [
        "ipp://other.local/ipp/print",
        "ipp://192.168.1.21/ipp/print",
        "ipp://notoffice.local/ipp/print",
        "ipp://office.local.evil.example/ipp/print",
        "ipp://evil.example/office.local",
        "file:///dev/null",
        "usb://HP/LaserJet",
    ] {
        assert_eq!(network_listed(network(), uri), 1, "{uri}");
    }
}

#[test]
fn an_ipv6_address_is_matched_in_brackets() {
    let mut printer = network();
    printer.host = None;
    printer.address = Some("fe80::1".parse().unwrap());
    assert_eq!(network_listed(printer.clone(), "ipp://[fe80::1]:631/x"), 0);
    assert_eq!(network_listed(printer, "ipp://[fe80::2]:631/x"), 1);
}

#[test]
fn a_dnssd_queue_is_matched_by_the_service_name_or_by_its_uuid() {
    let by_name = "dnssd://Office._ipps._tcp.local/?uuid=ffffffff-ffff-ffff-ffff-ffffffffffff";
    assert_eq!(network_listed(network(), by_name), 0);
    let mut spaced = network();
    spaced.service = SafeText::new("Floor 2", 120);
    assert_eq!(
        network_listed(spaced, "dnssd://Floor%202._ipps._tcp.local/"),
        0
    );
    let by_uuid = "dnssd://Renamed._ipp._tcp.local/?uuid=0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
    assert_eq!(network_listed(network(), by_uuid), 0);
    assert_eq!(
        network_listed(network(), "dnssd://Office2._ipps._tcp.local/"),
        1
    );
    assert_eq!(
        network_listed(network(), "dnssd://Office._ipp._tcp.local/"),
        1
    );
    let any_scheme = "ipp://x.example/?uuid=0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
    assert_eq!(network_listed(network(), any_scheme), 0);
}

#[test]
fn a_network_printer_without_host_address_or_uuid_is_never_hidden_by_a_uri() {
    let mut bare = network();
    bare.host = None;
    bare.address = None;
    bare.uuid = None;
    bare.service = SafeText::new("Zzz", 120);
    assert_eq!(network_listed(bare, "ipp://office.local/"), 1);
}

#[test]
fn a_uri_without_a_scheme_separator_matches_nothing() {
    assert!(!network_in("mailto:office.local", &network()));
}

#[test]
fn escapes_are_read_and_bad_ones_are_left_alone() {
    assert_eq!(decoded("usb://HP/Laser%20Jet"), "usb://hp/laser jet");
    assert_eq!(decoded("a%2"), "a%2");
    assert_eq!(decoded("a%zz"), "a%zz");
    assert_eq!(decoded("%41%42"), "ab");
    assert_eq!(decoded("%"), "%");
    assert_eq!(decoded("a%+1b"), "a%+1b", "a sign is not a digit");
    assert_eq!(decoded("%e9%41"), "\u{fffd}a");
    assert_eq!(
        decoded("%ff"),
        "\u{fffd}",
        "bytes that are not text are replaced"
    );
}

#[test]
fn the_host_of_an_authority_has_no_port_user_or_final_dot() {
    assert_eq!(host_of("office.local"), "office.local");
    assert_eq!(host_of("office.local:631"), "office.local");
    assert_eq!(host_of("a:b@office.local:631"), "office.local");
    assert_eq!(host_of("office.local."), "office.local");
    assert_eq!(host_of("[fe80::1]:631"), "fe80::1");
    assert_eq!(host_of("[fe80::1]"), "fe80::1");
    assert_eq!(host_of(""), "");
}
