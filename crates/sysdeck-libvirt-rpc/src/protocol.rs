//! The numbers of the remote program of libvirt (`remote_protocol.x`) that the handshake uses.
//! The ones of step 9c go here too. These are checked against a real libvirtd in step 10, not
//! only against our fake.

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
