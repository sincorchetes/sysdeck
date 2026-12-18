#![allow(dead_code)]

use sysdeck_machine_spec::{AllowList, ByteSize, HostContext, HostPath};

pub const WINDOWS11: &str = include_str!("../../profiles/windows11.toml");
pub const LINUX: &str = include_str!("../../profiles/linux.toml");
pub const GPU: &str = include_str!("../../profiles/gpu-passthrough.toml");

pub fn host() -> HostContext {
    let home = HostPath::new("/home/ana").unwrap();
    let allowed = AllowList::new(
        &[
            HostPath::new("~/isos").unwrap(),
            HostPath::new("/var/lib/libvirt/images").unwrap(),
        ],
        &home,
    )
    .unwrap();
    HostContext {
        cpus: 16,
        mem_total: ByteSize::parse("64GiB").unwrap(),
        home,
        allowed,
    }
}

/// The windows11 profile with `extra` appended (a table at the end of the file).
pub fn with(base: &str, extra: &str) -> String {
    format!("{base}\n{extra}\n")
}
