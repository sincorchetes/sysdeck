#![allow(dead_code)]

use sysdeck_machine_spec::{AllowList, Applicable, ByteSize, HostContext, HostPath, Loaded};

pub const WINDOWS11: &str = include_str!("../../../sysdeck-machine-spec/profiles/windows11.toml");
pub const LINUX: &str = include_str!("../../../sysdeck-machine-spec/profiles/linux.toml");
pub const GPU: &str = include_str!("../../../sysdeck-machine-spec/profiles/gpu-passthrough.toml");

pub fn home() -> HostPath {
    HostPath::new("/home/ana").expect("home")
}

pub fn host() -> HostContext {
    let allowed = AllowList::new(
        &[
            HostPath::new("~/isos").expect("path"),
            HostPath::new("/var/lib/libvirt/images").expect("path"),
        ],
        &home(),
    )
    .expect("allow list");
    HostContext {
        cpus: 16,
        mem_total: ByteSize::parse("64GiB").expect("size"),
        home: home(),
        allowed,
    }
}

pub fn applicable(toml: &str) -> Applicable {
    match sysdeck_machine_spec::load(toml.as_bytes(), &host()).expect("profile loads") {
        Loaded::Applicable(applicable) => applicable,
        Loaded::Draft(_) => panic!("a draft, not an applicable profile"),
    }
}

/// The golden file of a profile, rewritten when `UPDATE_GOLDEN` is set.
pub fn golden(name: &str, actual: &str) -> String {
    let path = format!("{}/tests/golden/{name}.xml", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, actual).expect("write golden");
    }
    std::fs::read_to_string(&path).expect("golden file")
}
