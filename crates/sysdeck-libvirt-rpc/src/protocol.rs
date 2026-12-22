//! The numbers of the remote program of libvirt (`remote_protocol.x`).
//! Checked on 2026-12-19 against `remote_protocol.x`, `virnetprotocol.x`, `libvirt-domain.h` and
//! `virterror.h` from the sources of libvirt; step 10 checks them against a real libvirtd.

use crate::acl::procedures;

/// The program every call of the daemon belongs to.
pub const PROGRAM: u32 = 0x2000_8086;
pub const VERSION: u32 = 1;

procedures! {
    /// The calls of the connection itself.
    procedure {
        CONNECT_OPEN = 1 => ["connect:getattr"];
        CONNECT_CLOSE = 2 => [];
        AUTH_LIST = 66 => [];
        AUTH_POLKIT = 70 => [];
    }
    /// The reads. `GET_XML_DESC` also needs `domain:read_secure` when the secure flag is sent,
    /// which the client never does.
    read {
        DOMAIN_GET_XML_DESC = 14 => ["domain:read"];
        DOMAIN_GET_AUTOSTART = 15 => ["domain:read"];
        DOMAIN_LOOKUP_BY_UUID = 24 => ["domain:getattr"];
        DOMAIN_IS_PERSISTENT = 151 => ["domain:read"];
        CONNECT_LIST_ALL_DOMAINS = 273 => ["connect:search_domains", "domain:getattr"];
        CONNECT_GET_ALL_DOMAIN_STATS = 344 => ["connect:search_domains", "domain:read"];
    }
    /// What changes a machine, or gives control of it (the console is `open_device`). A shutdown and a reboot are `init_control`, not `stop`; with the
    /// guest-agent flags they would also need `domain:write`, and the client never sends flags.
    write {
        DOMAIN_REBOOT = 27 => ["domain:init_control"];
        DOMAIN_RESUME = 28 => ["domain:suspend"];
        DOMAIN_SET_AUTOSTART = 29 => ["domain:write"];
        DOMAIN_SUSPEND = 34 => ["domain:suspend"];
        DOMAIN_CREATE_WITH_FLAGS = 196 => ["domain:start"];
        DOMAIN_DESTROY_FLAGS = 234 => ["domain:stop"];
        DOMAIN_SHUTDOWN_FLAGS = 258 => ["domain:init_control"];
        DOMAIN_OPEN_CONSOLE = 201 => ["domain:open_device"];
    }
    /// Freezing and thawing the file systems of a guest through its agent (`remote_protocol.x` of
    /// libvirt 12.8.0, read on 2026-12-23). **Both ask for the same permission**, `fs_freeze`: the thaw
    /// has none of its own. The client sends no flags and no mount points.
    guest {
        DOMAIN_FSFREEZE = 335 => ["domain:fs_freeze"];
        DOMAIN_FSTHAW = 336 => ["domain:fs_freeze"];
    }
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
    /// What the freeze of a guest answers (`qemuDomainAgentAvailable`, `qemu_agent.c`; libvirt 12.8.0).
    /// The domain is not running, which includes paused: only `RUNNING` has an agent to ask.
    pub const OPERATION_INVALID: i32 = 55;
    /// A job could not be had in time.
    pub const OPERATION_TIMEOUT: i32 = 68;
    /// Valid use, unsupported: the guest has no agent configured (the client never sends the
    /// mount points or flags that the same code would mean otherwise).
    pub const ARGUMENT_UNSUPPORTED: i32 = 74;
    /// The agent is not connected, or did not answer the synchronization: nothing was sent.
    pub const AGENT_UNRESPONSIVE: i32 = 86;
    /// The agent did not answer the command in time: **the guest may be frozen now**.
    pub const AGENT_COMMAND_TIMEOUT: i32 = 112;
}
