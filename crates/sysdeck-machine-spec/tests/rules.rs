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
fn a_disk_boot_entry_needs_a_real_disk_not_only_a_cdrom() {
    let only_cdrom = lin("[\"disk\", \"cdrom\"]", "[\"disk\"]")
        .replace(
            "id = \"system\"\nbus = \"virtio\"",
            "id = \"system\"\ncdrom = true\nbus = \"sata\"",
        )
        .replace("cache = \"writeback\"\n", "")
        .replace(
            "source = { new = { pool = \"default\", format = \"qcow2\", size = \"40GiB\" } }",
            "source = { volume = { pool = \"p\", name = \"a.iso\" } }",
        );
    conflict(&only_cdrom);
}

#[test]
fn the_nvme_bus_is_refused_and_the_error_names_it_and_the_allowed_buses() {
    for machine in ["q35", "pc"] {
        let text = lin("bus = \"virtio\"", "bus = \"nvme\"").replace(
            "template = \"linux\"",
            &format!("template = \"linux\"\nmachine = \"{machine}\""),
        );
        let Err(SpecError::Toml(message)) = run(&text) else {
            panic!("nvme must be refused on {machine}");
        };
        assert!(message.contains("nvme"), "{message}");
        assert!(
            ["virtio", "sata", "scsi"]
                .iter()
                .all(|bus| message.contains(bus))
        );
    }
    for bus in ["virtio", "sata", "scsi"] {
        let text = lin("bus = \"virtio\"", &format!("bus = \"{bus}\""));
        assert!(run(&text).is_ok(), "{bus}");
    }
}

#[test]
fn a_new_disk_is_at_least_one_mebibyte() {
    assert!(run(&lin("size = \"40GiB\"", "size = \"1MiB\"")).is_ok());
    assert!(matches!(
        run(&lin("size = \"40GiB\"", "size = \"1048575B\"")),
        Err(SpecError::Invalid { .. })
    ));
}

#[test]
fn a_nat_card_and_a_bridged_one_say_different_things() {
    let nat = run(&with(LINUX, "[[networks]]\ntype = \"nat\"")).unwrap_err();
    assert_eq!(
        nat,
        SpecError::Conflict("a nat card names a `network` and no `device`")
    );
    let bridge = run(&with(LINUX, "[[networks]]\ntype = \"bridge\"")).unwrap_err();
    assert_eq!(
        bridge,
        SpecError::Conflict("a bridge or macvtap card names a `device` and no `network`")
    );
}

#[test]
fn autostart_is_confirmed_plus_only_with_a_pci_device() {
    let has =
        |text: &str| codes(text).contains(&("autostart_with_passthrough", Level::ConfirmPlus));
    assert!(has(GPU));
    assert!(!has(&GPU.replace("autostart = true", "autostart = false")));
    let usb_only = GPU.replace(
        "pci = \"0000:03:00.0\"\nalso = [\"0000:03:00.1\"]",
        "usb = \"1234:5678\"",
    );
    assert!(!has(&usb_only));
}

#[test]
fn four_thousand_ninety_six_virtual_cpus_are_the_most() {
    let cpus = |sockets: u32, cores: u32, threads: u32| {
        win(
            "sockets = 1\ncores = 4\nthreads = 2",
            &format!("sockets = {sockets}\ncores = {cores}\nthreads = {threads}"),
        )
    };
    assert!(run(&cpus(16, 32, 8)).is_ok());
    assert!(matches!(
        run(&cpus(16, 33, 8)),
        Err(SpecError::Invalid { .. })
    ));
    assert!(matches!(
        run(&cpus(2, 512, 8)),
        Err(SpecError::Invalid { .. })
    ));
}
