//! The example profiles load, say what they must, and take the same path from any source.

mod common;

use common::{GPU, LINUX, WINDOWS11, host};
use sysdeck_machine_spec::{
    CacheMode, Connection, CpuMode, DiskSource, Finding, FirmwareKind, GraphicsKind, Level, Loaded,
    MacSetting, Vcpus, check, load, parse,
};

fn applicable(text: &str) -> sysdeck_machine_spec::Applicable {
    match load(text.as_bytes(), &host()).unwrap() {
        Loaded::Applicable(applicable) => applicable,
        Loaded::Draft(_) => panic!("expected an applicable profile"),
    }
}

fn codes(findings: &[Finding]) -> Vec<(&'static str, Level)> {
    findings.iter().map(|f| (f.code, f.level)).collect()
}

#[test]
fn windows11_is_applicable_and_says_what_it_is() {
    let applicable = applicable(WINDOWS11);
    let profile = applicable.profile();
    assert_eq!(profile.name.as_str(), "win11-dev");
    assert_eq!(profile.connection, Connection::Session);
    assert_eq!(profile.firmware.kind, FirmwareKind::Uefi);
    assert!(profile.firmware.secure_boot);
    assert_eq!(profile.cpu.mode, CpuMode::HostPassthrough);
    assert_eq!(Vcpus::of(&profile.cpu).unwrap().get(), 8);
    assert_eq!(profile.memory.size.to_string(), "8GiB");
    assert_eq!(profile.graphics.unwrap().kind, GraphicsKind::Spice);
    assert!(profile.channels.guest_agent && !profile.channels.clipboard);
    assert_eq!(profile.disks.len(), 3);
    assert_eq!(profile.networks[0].mac, MacSetting::Auto);
    assert!(profile.host_devices.is_empty());
    assert_eq!(
        codes(applicable.findings()),
        [
            ("usb_redirect", Level::Warn),
            ("tpm_needs_swtpm", Level::Warn)
        ]
    );
}

#[test]
fn the_hash_of_an_image_is_kept_in_lower_case() {
    let profile = applicable(WINDOWS11);
    let hash = profile.profile().disks[2].sha256.as_ref().unwrap();
    assert_eq!(hash.as_str(), hash.as_str().to_lowercase());
}

#[test]
fn linux_is_applicable_with_its_confirmations() {
    let applicable = applicable(LINUX);
    let profile = applicable.profile();
    assert_eq!(profile.disks[0].cache, CacheMode::Writeback);
    assert!(matches!(profile.disks[1].source, DiskSource::File(_)));
    assert!(profile.shared_folders[0].read_only);
    assert_eq!(
        codes(applicable.findings()),
        [
            ("cache_writeback", Level::Warn),
            ("media_without_hash", Level::Warn),
            ("shared_folder", Level::Confirm)
        ]
    );
    assert_eq!(applicable.findings()[1].subject.as_deref(), Some("install"));
}

#[test]
fn the_passthrough_profile_is_a_draft_with_its_warnings() {
    let Loaded::Draft(draft) = load(GPU.as_bytes(), &host()).unwrap() else {
        panic!("a profile with host devices must load as a draft");
    };
    assert_eq!(draft.profile().host_devices.len(), 2);
    let codes = codes(draft.findings());
    for expected in [
        ("host_devices_cannot_be_applied_yet", Level::Warn),
        ("host_pci", Level::ConfirmPlus),
        ("host_usb", Level::Confirm),
        ("autostart_with_passthrough", Level::ConfirmPlus),
        ("autostart", Level::Warn),
    ] {
        assert!(codes.contains(&expected), "{expected:?} in {codes:?}");
    }
}

#[test]
fn an_import_and_a_local_file_take_the_same_path() {
    for text in [WINDOWS11, LINUX, GPU] {
        let by_hand = check(parse(text.as_bytes()).unwrap(), &host()).unwrap();
        let loaded = load(text.as_bytes(), &host()).unwrap();
        let same = match loaded {
            Loaded::Draft(draft) => draft == by_hand,
            Loaded::Applicable(applicable) => by_hand
                .try_apply()
                .map(|a| a == applicable)
                .unwrap_or(false),
        };
        assert!(same);
    }
}

#[test]
fn memory_and_cpus_over_the_host_are_warnings_not_refusals() {
    let small = sysdeck_machine_spec::HostContext {
        cpus: 2,
        mem_total: sysdeck_machine_spec::ByteSize::parse("4GiB").unwrap(),
        ..host()
    };
    let Loaded::Applicable(applicable) = load(WINDOWS11.as_bytes(), &small).unwrap() else {
        panic!("still applicable");
    };
    let codes = codes(applicable.findings());
    assert!(codes.contains(&("vcpus_over_host", Level::Warn)));
    assert!(codes.contains(&("memory_over_host", Level::Warn)));
}

#[test]
fn memory_equal_to_the_hosts_is_not_over_it() {
    let exact = sysdeck_machine_spec::HostContext {
        cpus: 8,
        mem_total: sysdeck_machine_spec::ByteSize::parse("8GiB").unwrap(),
        ..host()
    };
    let Loaded::Applicable(applicable) = load(WINDOWS11.as_bytes(), &exact).unwrap() else {
        panic!("still applicable");
    };
    let names: Vec<_> = applicable.findings().iter().map(|f| f.code).collect();
    assert!(!names.contains(&"vcpus_over_host") && !names.contains(&"memory_over_host"));
}
