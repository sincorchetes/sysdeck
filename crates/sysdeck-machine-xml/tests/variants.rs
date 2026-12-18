mod common;

use common::{applicable, home, host};
use sysdeck_machine_spec::{Loaded, check};
use sysdeck_machine_xml::{read_domain, to_xml};

const KITCHEN_SINK: &str = r#"
schema = 1
name = "lab"
connection = "system"
machine = "pc"
boot = ["network", "disk"]
video = "qxl"
sound = "ac97"
usb_redirect = 4

[firmware]
type = "bios"
tpm = { model = "tis", version = "1.2" }

[cpu]
mode = "named"
model = "Skylake-Server"
sockets = 2
cores = 4
threads = 2

[memory]
size = "2GiB"
balloon = true

[graphics]
type = "spice"
listen = "local"
gl = true

[channels]
guest_agent = true
clipboard = true

[[disks]]
id = "a"
bus = "scsi"
cache = "directsync"
discard = "ignore"
source = { new = { pool = "fast", format = "raw", size = "10GiB" } }

[[disks]]
id = "b"
bus = "sata"
source = { file = { path = "/var/lib/libvirt/images/b.qcow2" } }

[[networks]]
type = "bridge"
device = "br0"
model = "e1000e"

[[networks]]
type = "macvtap"
device = "enp3s0"
model = "rtl8139"
"#;

#[test]
fn every_switch_of_the_schema_survives_a_round_trip() {
    let first = to_xml(&applicable(KITCHEN_SINK), &home()).expect("xml");
    let read = read_domain(first.as_bytes()).expect("reads");
    assert_eq!(read.unmapped, Vec::<String>::new(), "{first}");
    let Loaded::Applicable(again) = Loaded::of(check(read.profile, &host()).expect("checks"))
    else {
        panic!("a draft");
    };
    assert_eq!(to_xml(&again, &home()).expect("xml"), first);
}

#[test]
fn vnc_has_no_spice_only_elements() {
    let toml = KITCHEN_SINK
        .replace("type = \"spice\"", "type = \"vnc\"")
        .replace("clipboard = true", "clipboard = false");
    let xml = to_xml(&applicable(&toml), &home()).expect("xml");
    assert!(xml.contains("<graphics type=\"vnc\""));
    assert!(!xml.contains("clipboard") && !xml.contains("filetransfer"));
    let read = read_domain(xml.as_bytes()).expect("reads");
    assert_eq!(read.unmapped, Vec::<String>::new(), "{xml}");
}

#[test]
fn the_clipboard_is_off_unless_the_profile_turns_it_on() {
    let off = KITCHEN_SINK.replace("clipboard = true", "clipboard = false");
    let xml = to_xml(&applicable(&off), &home()).expect("xml");
    assert!(xml.contains("copypaste=\"no\"") && !xml.contains("com.redhat.spice.0"));
    let on = to_xml(&applicable(KITCHEN_SINK), &home()).expect("xml");
    assert!(on.contains("copypaste=\"yes\"") && on.contains("com.redhat.spice.0"));
}

#[test]
fn disk_letters_run_past_z() {
    let mut toml = String::from(
        "schema = 1\nname = \"many\"\n[cpu]\nmode = \"host-model\"\nsockets = 1\ncores = 1\nthreads = 1\n[memory]\nsize = \"1GiB\"\n",
    );
    for i in 0..30 {
        toml.push_str(&format!(
            "[[disks]]\nid = \"d{i}\"\nbus = \"virtio\"\nsource = {{ volume = {{ pool = \"p\", name = \"v{i}.img\" }} }}\n"
        ));
    }
    let xml = to_xml(&applicable(&toml), &home()).expect("xml");
    for dev in ["vda", "vdz", "vdaa", "vdad"] {
        assert!(xml.contains(&format!("dev=\"{dev}\"")), "{dev}");
    }
}

#[test]
fn an_nvme_disk_has_no_xml_and_is_an_error_not_a_guess() {
    let toml = KITCHEN_SINK
        .replace("bus = \"scsi\"", "bus = \"nvme\"")
        .replace("machine = \"pc\"", "machine = \"q35\"");
    assert!(to_xml(&applicable(&toml), &home()).is_err());
}

#[test]
fn every_cache_mode_and_video_model_comes_back_as_it_went() {
    for cache in ["none", "writethrough", "writeback", "directsync", "unsafe"] {
        let toml = KITCHEN_SINK.replace("cache = \"directsync\"", &format!("cache = \"{cache}\""));
        let xml = to_xml(&applicable(&toml), &home()).expect("xml");
        assert!(xml.contains(&format!("cache=\"{cache}\"")), "{cache}");
        let read = read_domain(xml.as_bytes()).expect("reads");
        assert_eq!(read.unmapped, Vec::<String>::new(), "{cache}");
        let mapped = format!("{:?}", read.profile.disks[0].cache).to_lowercase();
        assert_eq!(mapped, cache);
    }
    for video in ["virtio", "qxl", "vga"] {
        let toml = KITCHEN_SINK.replace("video = \"qxl\"", &format!("video = \"{video}\""));
        let xml = to_xml(&applicable(&toml), &home()).expect("xml");
        let read = read_domain(xml.as_bytes()).expect("reads");
        assert_eq!(format!("{:?}", read.profile.video).to_lowercase(), video);
    }
}
