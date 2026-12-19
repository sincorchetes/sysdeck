//! The numbers of the remote program of libvirt (`remote_protocol.x`).
//! Checked on 2026-12-19 against `remote_protocol.x`, `virnetprotocol.x`, `libvirt-domain.h` and
//! `virterror.h` from the sources of libvirt; step 10 checks them against a real libvirtd.

/// The program every call of the daemon belongs to.
pub const PROGRAM: u32 = 0x2000_8086;
pub const VERSION: u32 = 1;

pub mod procedure {
    pub const CONNECT_OPEN: i32 = 1;
    pub const CONNECT_CLOSE: i32 = 2;
    pub const AUTH_LIST: i32 = 66;
    pub const AUTH_POLKIT: i32 = 70;
}

/// `virConnectOpen` flag: the connection may not change anything.
pub const CONNECT_READ_ONLY: u32 = 1;
/// `REMOTE_AUTH_TYPE_LIST_MAX`.
pub const MAX_AUTH_TYPES: usize = 20;
pub const MAX_URI_BYTES: usize = 1024;
/// The text of an error of the daemon that we keep.
pub const MAX_ERROR_TEXT_BYTES: usize = 4096;

/// What `qemu:///system` is asked as.
pub const SYSTEM_URI: &str = "qemu:///system";
pub const SYSTEM_SOCKET: &str = "/run/libvirt/libvirt-sock";
pub const SYSTEM_SOCKET_READ_ONLY: &str = "/run/libvirt/libvirt-sock-ro";

/// The procedures of the reads of step 9c-1, with the numbers of `remote_protocol.x`.
pub mod read {
    pub const DOMAIN_GET_XML_DESC: i32 = 14;
    pub const DOMAIN_GET_AUTOSTART: i32 = 15;
    pub const DOMAIN_LOOKUP_BY_UUID: i32 = 24;
    pub const DOMAIN_IS_PERSISTENT: i32 = 151;
    pub const CONNECT_LIST_ALL_DOMAINS: i32 = 273;
    pub const CONNECT_GET_ALL_DOMAIN_STATS: i32 = 344;
}

/// The flags of `libvirt-domain.h` that those procedures take.
pub mod flags {
    /// `VIR_CONNECT_LIST_DOMAINS_*`, also the filters of the bulk stats.
    pub const LIST_ACTIVE: u32 = 1;
    pub const LIST_PERSISTENT: u32 = 1 << 2;
    pub const LIST_AUTOSTART: u32 = 1 << 10;
    /// `VIR_DOMAIN_STATS_*`: what a bulk stats call is asked for.
    pub const STATS_STATE: u32 = 1;
    pub const STATS_CPU_TOTAL: u32 = 1 << 1;
    pub const STATS_BALLOON: u32 = 1 << 2;
    pub const STATS_VCPU: u32 = 1 << 3;
    pub const STATS_INTERFACE: u32 = 1 << 4;
    pub const STATS_BLOCK: u32 = 1 << 5;
    /// `VIR_DOMAIN_XML_INACTIVE`. `VIR_DOMAIN_XML_SECURE` (bit 0) is never sent: it puts a
    /// password in the text.
    pub const XML_INACTIVE: u32 = 1 << 1;
}

/// `virErrorNumber` values the client tells apart (`virterror.h`).
pub mod error_code {
    pub const NO_SUPPORT: i32 = 3;
    pub const OPERATION_DENIED: i32 = 29;
    pub const NO_DOMAIN: i32 = 42;
    pub const AUTH_FAILED: i32 = 45;
    pub const AUTH_CANCELLED: i32 = 79;
    pub const ACCESS_DENIED: i32 = 88;
    pub const AUTH_UNAVAILABLE: i32 = 94;
}
