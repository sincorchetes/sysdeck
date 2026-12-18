use sysdeck_ipp::{SafeText, Uri, wire::StringKind};

use super::*;
use crate::fixtures::printer;

const WHEN: i64 = 1_766_059_200;

fn keywords(name: &str, words: &[&str]) -> Attribute {
    Attribute::keywords(name, words)
}

fn sheet(printer: &Printer, extra: &[Attribute]) -> Vec<(String, String)> {
    rust_i18n::set_locale("en-US");
    page(&Facts {
        printer,
        is_default: true,
        extra,
        when: WHEN,
        version: "9.9.9",
    })
    .lines
}

fn value<'a>(lines: &'a [(String, String)], label: &str) -> &'a str {
    &lines.iter().find(|(l, _)| l == label).unwrap().1
}

#[test]
fn the_fields_that_every_printer_has_are_always_there() {
    let lines = sheet(&printer("hp"), &[]);
    assert_eq!(value(&lines, "Printer"), "hp");
    assert_eq!(value(&lines, "Model"), "Acme LaserJet");
    assert_eq!(value(&lines, "State"), "idle");
    assert_eq!(value(&lines, "Default"), "yes");
    assert_eq!(value(&lines, "Date and time"), "2025-12-18 12:00 UTC");
    assert_eq!(value(&lines, "sysdeck version"), "9.9.9");
    assert_eq!(value(&lines, "Location"), "Office");
}

#[test]
fn what_the_device_does_not_say_is_not_reported_and_not_guessed() {
    let lines = sheet(&printer("hp"), &[]);
    for label in [
        "Driver",
        "Connection",
        "Device URI",
        "Host",
        "Port",
        "Resource",
        "Protocol",
        "Printer UUID",
        "Description",
        "Firmware",
        "Formats",
        "Color modes",
        "Sides",
        "Paper sizes",
        "Default paper",
        "Resolutions",
        "Default resolution",
    ] {
        assert_eq!(value(&lines, label), "not reported", "{label}");
    }
}

#[test]
fn a_network_printer_has_its_uri_taken_apart_without_credentials() {
    let mut made = printer("brother");
    made.device_uri = Some(Uri::new("ipps://carol:secret@printer.lan:8631/ipp/print").unwrap());
    made.uuid = Some(SafeText::new("urn:uuid:abc", 255));
    made.info = SafeText::new("Second floor", 255);
    let lines = sheet(&made, &[]);
    assert_eq!(
        value(&lines, "Device URI"),
        "ipps://printer.lan:8631/ipp/print"
    );
    assert_eq!(value(&lines, "Host"), "printer.lan");
    assert_eq!(value(&lines, "Port"), "8631");
    assert_eq!(value(&lines, "Resource"), "/ipp/print");
    assert_eq!(value(&lines, "Protocol"), "IPPS");
    assert_eq!(value(&lines, "Connection"), "IPPS");
    assert_eq!(value(&lines, "Printer UUID"), "urn:uuid:abc");
    assert_eq!(value(&lines, "Description"), "Second floor");
    assert!(
        lines
            .iter()
            .all(|(_, v)| !v.contains("secret") && !v.contains("carol"))
    );
}

#[test]
fn the_parts_of_a_uri_cover_ipv6_no_port_and_no_resource() {
    let some = |text: &str| Some(text.to_owned());
    assert_eq!(
        parts("socket://192.168.1.5:9100"),
        (some("192.168.1.5"), some("9100"), None)
    );
    assert_eq!(
        parts("ipp://[fe80::1]:631/printers/x"),
        (some("fe80::1"), some("631"), some("/printers/x"))
    );
    assert_eq!(
        parts("ipp://[fe80::1]/x"),
        (some("fe80::1"), None, some("/x"))
    );
    assert_eq!(
        parts("lpd://host/queue"),
        (some("host"), None, some("/queue"))
    );
    assert_eq!(
        parts("usb://HP/LaserJet?serial=1"),
        (some("HP"), None, some("/LaserJet?serial=1"))
    );
    assert_eq!(parts("not a uri"), (None, None, None));
    assert_eq!(parts("ipp://host:/x"), (some("host:"), None, some("/x")));
}

#[test]
fn the_attributes_of_the_printer_are_listed_and_a_long_list_is_cut() {
    let media: Vec<String> = (0..20).map(|n| format!("size-{n}")).collect();
    let media: Vec<&str> = media.iter().map(String::as_str).collect();
    let extra = [
        keywords(
            "document-format-supported",
            &["application/pdf", "image/jpeg"],
        ),
        keywords("sides-supported", &["one-sided", "two-sided-long-edge"]),
        keywords("media-supported", &media),
        Attribute::string("media-default", StringKind::Keyword, "iso_a4_210x297mm"),
        Attribute::string("printer-firmware-string-version", StringKind::Text, "1.2.3"),
        Attribute::new(
            "printer-resolution-supported",
            vec![
                Value::Resolution {
                    cross_feed: 600,
                    feed: 600,
                    units: 3,
                },
                Value::Resolution {
                    cross_feed: 236,
                    feed: 236,
                    units: 4,
                },
            ],
        ),
        Attribute::integer("print-color-mode-supported", 5),
    ];
    let lines = sheet(&printer("hp"), &extra);
    assert_eq!(value(&lines, "Formats"), "application/pdf, image/jpeg");
    assert_eq!(value(&lines, "Sides"), "one-sided, two-sided-long-edge");
    assert_eq!(value(&lines, "Default paper"), "iso_a4_210x297mm");
    assert_eq!(value(&lines, "Firmware"), "1.2.3");
    assert_eq!(value(&lines, "Resolutions"), "600x600 dpi, 236x236 dpcm");
    assert_eq!(
        value(&lines, "Color modes"),
        "not reported",
        "a value of the wrong kind is no value"
    );
    let paper = value(&lines, "Paper sizes");
    assert!(paper.starts_with("size-0, size-1,"), "{paper}");
    assert!(paper.contains("size-11, and 8 more"), "{paper}");
    assert!(!paper.contains("size-12"), "{paper}");
}

#[test]
fn a_list_of_exactly_the_limit_is_not_cut() {
    let media: Vec<String> = (0..12).map(|n| format!("m{n}")).collect();
    let media: Vec<&str> = media.iter().map(String::as_str).collect();
    let lines = sheet(&printer("hp"), &[keywords("media-supported", &media)]);
    assert!(!value(&lines, "Paper sizes").contains("more"));
}

#[test]
fn hostile_values_come_out_without_controls_marks_or_length() {
    let hostile = "a\u{1b}]52;c;AAAA\u{7}\u{202e}b\u{200b}c\n".to_owned() + &"z".repeat(5000);
    let extra = [Attribute::string(
        "printer-firmware-string-version",
        StringKind::Text,
        &hostile,
    )];
    let lines = sheet(&printer("hp"), &extra);
    let firmware = value(&lines, "Firmware");
    assert!(firmware.chars().count() <= MAX_VALUE, "{}", firmware.len());
    assert!(
        !firmware
            .chars()
            .any(|c| c.is_control() || c == '\u{202e}' || c == '\u{200b}')
    );
}

#[test]
fn a_model_is_driverless_only_when_it_says_so_and_a_default_says_no() {
    assert_eq!(
        driver("Acme IPP Everywhere Printer").as_deref(),
        Some("driverless")
    );
    assert_eq!(
        driver("Generic driverless printer").as_deref(),
        Some("driverless")
    );
    assert_eq!(driver("Acme LaserJet"), None);
    let mut other = printer("hp");
    other.make_and_model = SafeText::new("Acme IPP Everywhere", 255);
    let lines = page(&Facts {
        printer: &other,
        is_default: false,
        extra: &[],
        when: 0,
        version: "1",
    })
    .lines;
    assert_eq!(value(&lines, "Default"), "no");
    assert_eq!(value(&lines, "Driver"), "driverless");
}
