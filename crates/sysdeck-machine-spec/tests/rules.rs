//! The cross-checks, the paths and the dangerous options, through the whole `load` path.

mod common;

use common::{GPU, LINUX, WINDOWS11, host, with};
use sysdeck_machine_spec::{Level, Loaded, PathRefusal, SpecError, load};

fn run(text: &str) -> Result<Loaded, SpecError> {
    load(text.as_bytes(), &host())
}

fn conflict(text: &str) {
    assert!(
        matches!(run(text), Err(SpecError::Conflict(_))),
        "{:.100}",
        text
    );
}

fn codes(text: &str) -> Vec<(&'static str, Level)> {
    let findings = match run(text).unwrap() {
        Loaded::Applicable(a) => a.findings().to_vec(),
        Loaded::Draft(d) => d.findings().to_vec(),
    };
    findings.iter().map(|f| (f.code, f.level)).collect()
}

fn win(from: &str, to: &str) -> String {
    assert!(WINDOWS11.contains(from), "{from:?}");
    WINDOWS11.replacen(from, to, 1)
}

fn lin(from: &str, to: &str) -> String {
    assert!(LINUX.contains(from), "{from:?}");
    LINUX.replacen(from, to, 1)
}

#[test]
fn duplicates_are_refused() {
    conflict(&win("id = \"drivers\"", "id = \"install\""));
    conflict(&with(
        LINUX,
        "[[networks]]\ntype = \"nat\"\nnetwork = \"d\"\nmac = \"52:54:00:12:34:56\"",
    ));
    conflict(&with(
        LINUX,
        "[[shared_folders]]\ntag = \"share\"\nhost_path = \"~/other\"",
    ));
    conflict(&win("[\"cdrom\", \"disk\"]", "[\"disk\", \"disk\"]"));
}

#[test]
fn boot_names_only_what_exists() {
    let network =
        "[[networks]]\ntype = \"nat\"\nnetwork = \"default\"\nmac = \"52:54:00:12:34:56\"";
    let without_network = LINUX.replace(network, "");
    assert!(run(&without_network).is_ok());
    assert!(run(&lin("boot = [\"disk\", \"cdrom\"]", "boot = [\"network\"]")).is_ok());
    conflict(&without_network.replace("boot = [\"disk\", \"cdrom\"]", "boot = [\"network\"]"));
    conflict(&lin("cdrom = true", "cdrom = false"));
}

#[test]
fn buses_and_firmware_must_fit_the_machine() {
    conflict(
        &win("bus = \"virtio\"\ncache", "bus = \"nvme\"\ncache")
            .replace("machine = \"q35\"", "machine = \"pc\""),
    );
    conflict(&win(
        "id = \"install\"\ncdrom = true\nbus = \"sata\"",
        "id = \"install\"\ncdrom = true\nbus = \"nvme\"",
    ));
    conflict(&win(
        "source = { volume = { pool = \"isos\", name = \"Win11_24H2.iso\" } }",
        "source = { new = { pool = \"p\", format = \"raw\", size = \"1GiB\" } }",
    ));
    conflict(&win(
        "discard = \"unmap\"",
        "discard = \"unmap\"\nsha256 = \"3d1f0c6a9b7e4f2a8c5d1e0b7a6f93c4d2e8b1a0c7f6e5d4b3a29180f7e6d5c4\"",
    ));
    conflict(&win("machine = \"q35\"", "machine = \"pc\""));
    conflict(&win("type = \"uefi\"", "type = \"bios\""));
    conflict(&LINUX.replace("host-model", "named"));
    conflict(&lin(
        "mode = \"host-model\"",
        "mode = \"host-model\"\nmodel = \"x\"",
    ));
}

#[test]
fn network_cards_name_a_network_or_a_device() {
    conflict(&with(LINUX, "[[networks]]\ntype = \"nat\""));
    conflict(&with(
        LINUX,
        "[[networks]]\ntype = \"nat\"\nnetwork = \"a\"\ndevice = \"br0\"",
    ));
    conflict(&with(LINUX, "[[networks]]\ntype = \"bridge\""));
    conflict(&with(
        LINUX,
        "[[networks]]\ntype = \"macvtap\"\nnetwork = \"a\"",
    ));
    assert!(
        codes(&with(
            LINUX,
            "[[networks]]\ntype = \"bridge\"\ndevice = \"br0\""
        ))
        .contains(&("network_on_host_lan", Level::Confirm))
    );
}

#[test]
fn disk_paths_must_be_inside_the_allowed_folders() {
    for path in ["~/isos/ok.iso", "/var/lib/libvirt/images/a.qcow2"] {
        assert!(
            run(&lin("~/isos/debian-13-netinst.iso", path)).is_ok(),
            "{path}"
        );
    }
    for (path, why) in [
        ("/dev/sda", PathRefusal::OutsideAllowList),
        ("~/.ssh/id_ed25519", PathRefusal::OutsideAllowList),
        ("/var/lib/libvirt/images2/a", PathRefusal::OutsideAllowList),
        ("/var/lib/libvirt/images", PathRefusal::OutsideAllowList),
        ("/etc/shadow", PathRefusal::OutsideAllowList),
    ] {
        assert_eq!(
            run(&lin("~/isos/debian-13-netinst.iso", path)).unwrap_err(),
            SpecError::Path(why),
            "{path}"
        );
    }
    for path in [
        "~/isos/../.ssh/id",
        "/var/lib/libvirt/images/../../../../etc/passwd",
        "isos/a.iso",
        "~/isos//a",
    ] {
        assert!(
            matches!(
                run(&lin("~/isos/debian-13-netinst.iso", path)),
                Err(SpecError::Toml(_))
            ),
            "{path}"
        );
    }
}

#[test]
fn shared_folder_sources_must_be_subfolders() {
    for (path, ok) in [
        ("~/vmshare", true),
        ("/srv/share", true),
        ("/", false),
        ("/home", false),
        ("/etc", false),
        ("/var", false),
        ("/root", false),
        ("/home/ana", false),
        ("/dev/shm", false),
    ] {
        assert_eq!(run(&lin("~/vmshare", path)).is_ok(), ok, "{path}");
    }
}

#[test]
fn the_dangerous_options_ask_the_right_level() {
    assert!(
        codes(&win("cache = \"none\"", "cache = \"unsafe\""))
            .contains(&("cache_unsafe", Level::Confirm))
    );
    assert!(
        codes(&win("autostart = false", "autostart = true")).contains(&("autostart", Level::Warn))
    );
    assert!(
        codes(&win("connection = \"session\"", "connection = \"system\""))
            .contains(&("system_connection", Level::Warn))
    );
    assert!(
        codes(&lin(
            "host_path = \"~/vmshare\"",
            "host_path = \"~/vmshare\"\nread_only = false"
        ))
        .contains(&("shared_folder_writable", Level::Confirm))
    );
    assert!(
        !codes(WINDOWS11)
            .iter()
            .any(|(code, _)| code.starts_with("host_"))
    );
}

#[test]
fn the_clipboard_with_passthrough_asks_for_a_confirmation() {
    let text = GPU.replace("[firmware]", "[channels]\nclipboard = true\n\n[firmware]");
    assert!(codes(&text).contains(&("clipboard_with_passthrough", Level::Confirm)));
    assert!(
        !codes(GPU)
            .iter()
            .any(|(code, _)| *code == "clipboard_with_passthrough")
    );
}

#[test]
fn host_devices_are_one_kind_and_listed_once() {
    conflict(&with(GPU, "[[host_devices]]\nusb = \"046d:c52b\""));
    conflict(&with(GPU, "[[host_devices]]\npci = \"0000:03:00.1\""));
    conflict(&with(
        GPU,
        "[[host_devices]]\npci = \"0000:05:00.0\"\nusb = \"046d:c52b\"",
    ));
    conflict(&with(GPU, "[[host_devices]]"));
    conflict(&with(
        GPU,
        "[[host_devices]]\nusb = \"046d:c52b\"\nalso = [\"0000:03:00.1\"]",
    ));
    assert!(run(&with(GPU, "[[host_devices]]\npci = \"0000:05:00.0\"")).is_ok());
}

#[test]
fn byte_flips_and_truncations_never_panic() {
    for text in [WINDOWS11, LINUX, GPU] {
        let bytes = text.as_bytes();
        for cut in 0..bytes.len() {
            let _ = load(&bytes[..cut], &host());
        }
        for at in (0..bytes.len()).step_by(3) {
            for byte in [0u8, b'"', b'[', b']', b'=', b'\n', b'{', b'-', 0xff, b'0'] {
                let mut copy = bytes.to_vec();
                copy[at] = byte;
                let _ = load(&copy, &host());
            }
        }
    }
}
