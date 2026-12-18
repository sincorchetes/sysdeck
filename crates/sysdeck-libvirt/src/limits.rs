//! The bounds of everything libvirt says (`docs/design/machines.md`, "Security rules"). Each is
//! checked before anything is allocated for the data it limits.

/// Domains of one connection.
pub const MAX_DOMAINS: usize = 500;
/// The XML of one domain, as libvirt gives it.
pub const MAX_XML_BYTES: usize = 1024 * 1024;
/// Characters of any text, after sanitizing.
pub const MAX_TEXT_CHARS: usize = 1024;
/// Characters of a domain name (libvirt itself allows less).
pub const MAX_NAME_CHARS: usize = 256;
/// Virtual CPUs of one domain.
pub const MAX_VCPUS: u32 = 4096;
/// Memory of one domain in KiB: 4 TiB, the same bound as the profile.
pub const MAX_MEMORY_KIB: u64 = 4 * 1024 * 1024 * 1024;
