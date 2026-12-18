mod common;

use common::{GPU, LINUX, WINDOWS11, applicable, golden, home};
use sysdeck_machine_xml::{to_xml, verify};

#[test]
fn windows11_matches_its_golden_file() {
    let xml = to_xml(&applicable(WINDOWS11), &home()).expect("xml");
    assert_eq!(xml, golden("windows11", &xml));
}

#[test]
fn linux_matches_its_golden_file() {
    let xml = to_xml(&applicable(LINUX), &home()).expect("xml");
    assert_eq!(xml, golden("linux", &xml));
}

#[test]
fn no_example_writes_a_host_device_a_namespace_or_a_hook() {
    for profile in [WINDOWS11, LINUX] {
        let xml = to_xml(&applicable(profile), &home()).expect("xml");
        for forbidden in [
            "hostdev",
            "qemu:",
            "commandline",
            "xmlns",
            "<seclabel",
            "<script",
            "<hook",
        ] {
            assert!(!xml.contains(forbidden), "{forbidden}");
        }
        assert_eq!(verify(&xml), Ok(()));
    }
}

#[test]
fn a_profile_with_host_devices_never_becomes_applicable() {
    use sysdeck_machine_spec::Loaded;
    let loaded = sysdeck_machine_spec::load(GPU.as_bytes(), &common::host()).expect("loads");
    assert!(matches!(loaded, Loaded::Draft(_)));
}

#[test]
fn values_are_escaped_not_concatenated() {
    let toml = WINDOWS11.replace(
        "Windows 11 development machine",
        "a <b> & 'd' </description><hostdev/>",
    );
    let xml = to_xml(&applicable(&toml), &home()).expect("xml");
    assert!(xml.contains("&lt;b&gt; &amp;"));
    assert!(!xml.contains("<hostdev"));
    assert_eq!(verify(&xml), Ok(()));
}

#[test]
fn the_writer_output_is_deterministic() {
    let profile = applicable(LINUX);
    assert_eq!(to_xml(&profile, &home()), to_xml(&profile, &home()));
}
